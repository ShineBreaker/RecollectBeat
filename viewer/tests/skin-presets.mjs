import assert from 'node:assert/strict';
import { classifyEntries } from '../www/importer.mjs';
import { ImportStore } from '../www/import-store.mjs';
import { atlasRequest, compile, describePack, PresetCatalog, preparePreset } from '../www/skin-packs.mjs';
import { GameplayHud, hudLayout } from '../www/gameplay-hud.mjs';
import { paintGauge } from '../www/hud-gauge.mjs';
import { ViewerBridge } from '../www/viewer.mjs';

const stickers = hudLayout({ widgets: [
  { type: 'custom_widget', instance_id: 'custom_widget:art', props: { image: 'mint#disc.png' } },
  { type: 'custom_widget', instance_id: 'custom_widget:label', props: { text: 'LIVE' } },
] }, 640, 360, input => input);
assert.deepEqual(stickers[0].base, [260, 120, 120, 120], 'Android image sticker bounds');
assert.deepEqual(stickers[1].base, [260, 164, 120, 32], 'Android text sticker bounds');

const blob = value => new Blob([value]);
const entries = ['a', 'b'].flatMap(id => [
  { path: `${id}/skin.json`, blob: blob(JSON.stringify({ id, schema_version: 2 })) },
  { path: `${id}/sprites/same.png`, blob: blob(id) },
  { path: `${id}/anim/textures/common/tex.png`, blob: blob(id) },
  { path: `${id}/sfx/ui/countdown.wav`, blob: blob(id) },
  { path: `${id}/layout.json`, blob: blob('{"widgets":[]}') },
]);
const result = await classifyEntries([...entries, { path: 'a/../invalid.png', blob: blob('!') }]);
assert.equal(result.errors.length, 1);
assert.equal(result.skinPacks.length, 2);
assert.equal(result.sfx.size, 0);
const packs = new Map();
for (const files of result.skinPacks) {
  const pack = await describePack(files);
  packs.set(pack.id, pack);
}
const plan = {
  components: {},
  sprites: { red: { pack: 'a', src: 'sprites/same.png' }, blue: { pack: 'b', src: 'sprites/same.png' } },
  animations: {
    Ready: { pack: 'a', archive: 'common', scene: 'ready', optional: true },
    Hit: { pack: 'b', archive: 'common', scene: 'hit' },
  },
  audio: { countdown: { pack: 'b', src: 'sfx/ui/countdown.wav' } },
  layouts: { gameplay: 'a#layout.json' },
};
const catalog = new PresetCatalog(packs, plan);
assert.deepEqual(catalog.bindings.get('a#common').optional, ['Ready']);
assert.equal(catalog.bindings.get('b#common').optional, undefined);
assert.equal(await (await catalog.animationTexture('b#common', 'tex')).text(), 'b');
const config = await preparePreset(packs, plan);
assert.equal(await config.audio.get('countdown').blob.text(), 'b');
assert.deepEqual(config.layout.widgets, []);
const cache = new Map();
const store = { atlas(key, value) { if (value) cache.set(key, value); return cache.get(key); } };
const calls = [];
class Compiler {
  source(pack, path, data) { calls.push([pack, path, data[0]]); }
  compile(text, edge) { assert.equal(edge, 2048); return text; }
  take_png() { return new Uint8Array([0]); }
  free() {}
}
const request = atlasRequest(packs, plan, 2048);
await compile(request, Compiler, store);
await compile(request, Compiler, store);
assert.deepEqual(calls, [['a', 'sprites/same.png', 97], ['b', 'sprites/same.png', 98]]);
request.sources.set('a#sprites/same.png', blob('c'));
await compile(request, Compiler, store);
assert.equal(calls.length, 4, 'same size and name, new content must miss cache');
assert.equal(cache.size, 2);
const db = new ImportStore({ indexedDBRef: null });
const old = new Map([['atlas.json', blob('{}')], ['atlas.png', blob('atlas')]]);
await db.save({ skin: old });
const migrated = await describePack((await db.load()).skin, 'legacy-imported');
await db.select([migrated, ...packs.values()], { preset: 'b#default', enabled: true });
assert.equal((await db.load()).skins.size, 3);
assert.equal((await db.load()).skin.size, 2);
assert.equal((await db.load()).active.preset, 'b#default');
await db.clear();
assert.equal((await db.load()).skins.size, 0);

const memory = new WebAssembly.Memory({ initial: 1 });
const bridge = new ViewerBridge({ hud_frame: () => 16 });
bridge.memory = memory;
const original = bridge.hudFrame();
assert.equal(bridge.hudFrame(), original);
memory.grow(1);
assert.notEqual(bridge.hudFrame(), original);
const words = bridge.hudFrame();
words.set([952, 10, 817, 20, 9260, 4, 702, 150, 500, 325, 400, 424, 440, 71, 8, 2, 1, 0, 16, -1, -1300], 3);
const labels = [], fills = [], translations = [], strokes = [];
let lastPoint = null;
const context = {
  setTransform() {}, clearRect() {}, save() {}, restore() {}, rotate() {}, scale() {},
  fillText(text) { labels.push(text); }, fillRect(...rect) { fills.push(rect); },
  translate(...xy) { translations.push(xy); },
  beginPath() { lastPoint = null; },
  moveTo(x, y) { lastPoint = [x, y]; },
  lineTo(x, y) { if (lastPoint) strokes.push([...lastPoint, x, y]); lastPoint = [x, y]; },
  closePath() {}, rect() {}, clip() {}, fill() {}, stroke() {}, strokeRect() {},
};
const canvas = { getContext: () => context, clientWidth: 1000, clientHeight: 720 };
const hud = new GameplayHud(canvas, text => {
  const { widgets } = JSON.parse(text);
  return JSON.stringify({ widgets: widgets.map(item => ({
    instance_id: item.type, visible: item.visible !== false, alpha: 1, z_index: 0,
    x: item.base[0], y: item.base[1], width: item.base[2], height: item.base[3], rotation_deg: 0,
  })) });
});
hud.draw(bridge, { loaded: true });
for (const label of ['952', '817', '10', '20', '92.60%  AAA', 'CLEAR  70.2%', 'JR', '71', '等候  1.3 s']) {
  assert.ok(labels.includes(label), label);
}
assert.ok(fills.length >= 20, 'both JR rows have five charge segments');
assert.ok(strokes.some(([x0, y0, x1, y1]) => x1 > x0 && y1 < y0), 'CLEAR gauge ramps up at the 70% step');
const x = translations[0][0];
labels.length = translations.length = 0;
words[21] |= 1;
words[47] = 10000;
hud.configure({ layout: { profiles: { 'gameplay.landscape': { widgets: [{ type: 'rival_score', visible: false }] } } } });
hud.draw(bridge, { loaded: true });
assert.ok(labels.includes('HP 33 / 40   ·   42 / 44'));
assert.equal(labels.includes('817'), false);
assert.ok(translations[0][0] > x, 'shake offset translates score');
let triangles = 0;
const clip = { images: [], data: Float32Array.from([3, 3, 25, -1, 8, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0]) };
const ctx = { ...context, globalAlpha: 1, beginPath() {}, moveTo() {}, lineTo() {}, closePath() {}, fill() { triangles++; } };
paintGauge(ctx, clip, 0, 0, 0, 50, 20);
assert.equal(triangles, 0);
paintGauge(ctx, clip, 1, 0, 0, 50, 20);
assert.equal(triangles, 1);
console.log('viewer skin preset and gameplay HUD tests passed');
