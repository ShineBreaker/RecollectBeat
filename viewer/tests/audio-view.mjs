import assert from 'node:assert/strict';
import { AudioView } from '../www/audio-view.mjs';

function select() {
  return {
    value: '',
    disabled: false,
    options: [],
    replaceChildren() {
      this.options = [];
    },
    appendChild(option) {
      this.options.push(option);
    },
    addEventListener() {},
  };
}

const controls = {
  useSongAudio: { checked: true, addEventListener() {} },
  useSfx: { checked: true, disabled: false, addEventListener() {} },
  sfxSet: select(),
  audioFile: { files: [], value: '', addEventListener() {} },
  clearAudio: { addEventListener() {} },
  audioOffset: { value: '0', addEventListener() {} },
  volume: { value: '80', addEventListener() {} },
  volumeValue: { textContent: '' },
  audioHint: { textContent: '' },
};
const documentRef = {
  createElement() {
    return { value: '', textContent: '' };
  },
};
const audio = {
  currentSet: 'legacy',
  setName: null,
  loaded: null,
  sfxSetName() {
    return this.currentSet;
  },
  setSfxSetName(name) {
    this.currentSet = name;
    this.setName = name;
  },
  clearSfx() {},
  loadSfxSet(name, manifest) {
    this.loaded = { name, manifest };
    return Promise.resolve();
  },
  sfxCount() {
    return 3;
  },
};
let sfxEnabled;
const view = new AudioView({
  audio,
  catalog: { sfxManifest: { sets: { default1: { just: 'hit.ogg' }, alt: {} } } },
  controls,
  getPlayback: () => ({ time: 0, speed: 1, playing: false }),
  onSongAudioChange: () => {},
  onSfxChange: (enabled) => {
    sfxEnabled = enabled;
  },
  onAudioFile: () => {},
  onStatus: () => {},
  documentRef,
});

view.populateSfxSets();
assert.deepEqual(
  controls.sfxSet.options.map((option) => option.value),
  ['default1', 'alt'],
);
assert.equal(controls.sfxSet.value, 'default1');
assert.equal(audio.setName, 'default1');
assert.equal(controls.useSfx.disabled, false);

const loaded = await view.setSfxSet('alt');
assert.equal(loaded, 3);
assert.deepEqual(audio.loaded, { name: 'alt', manifest: {} });

const emptyControls = {
  ...controls,
  sfxSet: select(),
  useSfx: { checked: true, disabled: false, addEventListener() {} },
  audioHint: { textContent: '' },
};
const emptyView = new AudioView({
  audio,
  catalog: { sfxManifest: { sets: {} } },
  controls: emptyControls,
  getPlayback: () => ({ time: 0, speed: 1, playing: false }),
  onSongAudioChange: () => {},
  onSfxChange: (enabled) => {
    sfxEnabled = enabled;
  },
  onAudioFile: () => {},
  onStatus: () => {},
  documentRef,
});
emptyView.populateSfxSets();
assert.equal(emptyControls.useSfx.disabled, true);
assert.equal(emptyControls.useSfx.checked, false);
assert.equal(sfxEnabled, false);

console.log('viewer audio view tests passed');
