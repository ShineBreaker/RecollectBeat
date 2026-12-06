import assert from 'node:assert/strict';
import { SkinView } from '../www/skin-view.mjs';

const pixels = new Uint8ClampedArray([200, 20, 180, 100, 20, 30, 40, 255]);
const imageData = { data: pixels };
const context = {
  drawImage() {},
  getImageData() {
    return imageData;
  },
};
const canvas = {
  getContext() {
    return context;
  },
};
const documentRef = {
  createElement() {
    return canvas;
  },
};
const catalog = {
  async readArcadeAtlas() {
    return { manifest: '{"version":1}', blob: { kind: 'atlas' } };
  },
  async readBuiltinAtlas() {
    return { manifest: '{"version":1,"builtin":true}', blob: { kind: 'atlas-svg', type: 'image/svg+xml' } };
  },
  async animationArchives() { return ['music', 'gmobject']; },
};
const viewerCalls = [];
const status = [];
let skinReady = 0;
const readyArgs = [];
const view = new SkinView({
  catalog,
  cardSelection: {
    async load(source, decode, archives) {
      assert.equal(source, catalog);
      assert.ok(archives.includes('music'));
      const image = await decode({ kind: 'card-select' });
      assert.equal(image.data.data[3], 100);
      return 1;
    },
    select() {},
  },
  elements: { badge: { textContent: '' }, stats: { textContent: '' } },
  getViewer: () => ({
    async loadAnimations(source, decode, archives) {
      assert.deepEqual(archives, ['gmobject']);
      return 2;
    },
    setSkin(...args) {
      viewerCalls.push(args);
      return { sprites: 7 };
    },
  }),
  onSkinReady: (report, flags) => {
    skinReady += 1;
    readyArgs.push(flags);
  },
  onStatus: (message) => status.push(message),
  documentRef,
  createImageBitmapRef: async () => ({ width: 2, height: 1 }),
  urlRef: { createObjectURL: (blob) => `blob:${blob.kind}`, revokeObjectURL() {} },
  consoleRef: { warn() {} },
});

// the fake document returns the same canvas for every createElement('img') call; decodeSvgImage
// needs an <img>-like receiver, so patch the factory minimally for the builtin decode path.
const realCreate = documentRef.createElement.bind(documentRef);
documentRef.createElement = (tag) => {
  if (tag !== 'img') return realCreate(tag);
  const listeners = {};
  return {
    naturalWidth: 2,
    naturalHeight: 1,
    addEventListener(type, listener) {
      listeners[type] = listener;
    },
    set src(value) {
      queueMicrotask(() => listeners.load?.());
    },
  };
};

const report = await view.load();
assert.deepEqual(report, { sprites: 7 });
assert.deepEqual(viewerCalls, [['{"version":1}', new Uint8Array(pixels.buffer), 2, 1]]);
assert.deepEqual(view.loaded, { sprites: 7, builtin: false });
assert.equal(skinReady, 1);
assert.deepEqual(readyArgs[0], { arcade: true });
assert.equal(status[0], '原版贴图已加载：7 个 sprite');
assert.equal(view.elements.badge.textContent, 'skin 7');
assert.equal(view.elements.stats.textContent, '7 sprites · 2×1');
assert.equal(view.hasArcade(), true);

// unchecking 原版贴图 uploads the builtin svg atlas instead of falling back to geometry
const before = viewerCalls.length;
view.select(false);
assert.equal(viewerCalls.length, before + 1);
assert.equal(viewerCalls[before][0], '{"version":1,"builtin":true}');
assert.deepEqual(view.loaded, { sprites: 7, builtin: true });
assert.equal(view.elements.badge.textContent, 'svg 7');

// re-checking restores the arcade atlas
view.select(true);
assert.equal(viewerCalls[viewerCalls.length - 1][0], '{"version":1}');
assert.deepEqual(view.loaded, { sprites: 7, builtin: false });

assert.equal(view.report().animationScenes, 3);

// An animation-only installation can use the renderer's geometry on both halves.
const animationToggles = [];
const moviesOnly = new SkinView({
  catalog: { readArcadeAtlas: async () => null, readBuiltinAtlas: async () => null },
  elements: view.elements,
  getViewer: () => ({
    loadAnimations: async () => 4,
    enableAnimations: enabled => animationToggles.push(enabled),
  }),
  onSkinReady() {}, onStatus() {},
});
await moviesOnly.load();
assert.equal(moviesOnly.report()?.animationScenes, 4);
assert.equal(moviesOnly.hasArcade(), true);
moviesOnly.select(false);
moviesOnly.select(true);
assert.deepEqual(animationToggles, [false, true]);

console.log('viewer skin view tests passed');
