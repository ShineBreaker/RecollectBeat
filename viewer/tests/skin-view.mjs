import assert from 'node:assert/strict';
import { SkinView } from '../www/skin-view.mjs';

const pixels = new Uint8ClampedArray([200, 20, 180, 100, 20, 30, 40, 255]);
const style = new Map();
const imageData = { data: pixels };
const context = {
  drawImage() {},
  getImageData() {
    return imageData;
  },
  putImageData(data) {
    this.put = data;
  },
};
const canvas = {
  getContext() {
    return context;
  },
  toBlob(callback) {
    callback({ kind: 'softened' });
  },
};
const documentRef = {
  createElement() {
    return canvas;
  },
  documentElement: {
    style: {
      setProperty(name, value) {
        style.set(name, value);
      },
    },
  },
};
const catalog = {
  async readAtlas() {
    return { manifest: '{"version":1}', blob: { kind: 'atlas' } };
  },
  async readUi(name) {
    assert.equal(name, 'card_select');
    return { kind: 'card-select' };
  },
};
const viewerCalls = [];
const status = [];
let skinReady = 0;
const view = new SkinView({
  catalog,
  elements: { badge: { textContent: '' }, stats: { textContent: '' } },
  getViewer: () => ({
    setSkin(...args) {
      viewerCalls.push(args);
      return { sprites: 7 };
    },
  }),
  onSkinReady: () => {
    skinReady += 1;
  },
  onStatus: (message) => status.push(message),
  documentRef,
  createImageBitmapRef: async () => ({ width: 2, height: 1 }),
  urlRef: { createObjectURL: (blob) => `blob:${blob.kind}` },
  consoleRef: { warn() {} },
});

const report = await view.load();
assert.deepEqual(report, { sprites: 7 });
assert.deepEqual(viewerCalls, [['{"version":1}', new Uint8Array(pixels.buffer), 2, 1]]);
assert.deepEqual(view.loaded, { sprites: 7, builtin: false });
assert.equal(skinReady, 1);
assert.equal(status[0], '原版贴图已加载：7 个 sprite');
assert.equal(view.elements.badge.textContent, 'skin 7');
assert.equal(view.elements.stats.textContent, '7 sprites · 2×1');

assert.equal(await view.softenCardSelect(), true);
assert.equal(pixels[3], 25);
assert.equal(style.get('--card-select-url'), 'url("blob:softened")');
assert.equal(context.put, imageData);

console.log('viewer skin view tests passed');
