import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (file) => fs.readFileSync(path.join(root, 'www', file), 'utf8');
const main = read('main.js');

const ownedByModules = [
  ['/api/library', 'library.mjs'],
  ['/api/charts', 'library.mjs'],
  ['/library/audio/', 'library.mjs'],
  ['/library/sfx/', 'library.mjs'],
  ['/skin/atlas.json', 'skin.mjs'],
  ['/skin/atlas.png', 'skin.mjs'],
  ['/skin/ui/', 'skin.mjs'],
  ['audioBuffer', 'audio.mjs'],
  ['audioSource', 'audio.mjs'],
  ['audioCtx', 'audio.mjs'],
  ['masterGain', 'audio.mjs'],
  ['sfxBuffers', 'audio.mjs'],
  ['sfxToken', 'audio.mjs'],
  ['sfxLoading', 'audio.mjs'],
  ['state_json', 'viewer.mjs'],
  ['loaded_json', 'viewer.mjs'],
  ['debug_json', 'viewer.mjs'],
  ['diagnostics_json', 'viewer.mjs'],
  ['timeline_json', 'viewer.mjs'],
  ['events_json', 'viewer.mjs'],
  ['set_chart', 'viewer.mjs'],
  ['set_options', 'viewer.mjs'],
  ['function densityFromChart', 'timeline.mjs'],
  ['function frameAtTime', 'timeline.mjs'],
  ['function timeAtX', 'timeline.mjs'],
  ['function xAtTime', 'timeline.mjs'],
  ['function parseViewerUrl', 'url.mjs'],
  ['function songUrl', 'url.mjs'],
  ['function cycleLoop', 'loop.mjs'],
  ['function normalizeLoop', 'loop.mjs'],
  ['function advanceClock', 'transport.mjs'],
  ['function resolveBoundary', 'transport.mjs'],
  ['class DetailView', 'detail.mjs'],
  ['function createDifficultyDigits', 'difficulty.mjs'],
  ['function difficultyFamily', 'difficulty.mjs'],
  ['class SongCardView', 'cards.mjs'],
  ['function availableDiffs', 'library.mjs'],
  ['function preferredDiff', 'library.mjs'],
  ['function resolveDiff', 'library.mjs'],
  ['function cycleBrowseDiff', 'library.mjs'],
  ['function displayedDiff', 'cards.mjs'],
  ['function keyboardShortcut', 'keyboard.mjs'],
  ['function hasFilePayload', 'files.mjs'],
  ['function isAudioFile', 'files.mjs'],
  ['function droppedFiles', 'files.mjs'],
  ['class TimelineView', 'timeline-view.mjs'],
  ['function normalizeFilters', 'library-view.mjs'],
  ['class LibraryView', 'library-view.mjs'],
  ['class AudioView', 'audio-view.mjs'],
  ['class OptionsView', 'options-view.mjs'],
  ['class LayoutView', 'layout-view.mjs'],
  ['class FileInputView', 'file-input-view.mjs'],
  ['function formatTime', 'playback-view.mjs'],
  ['function formatClock', 'playback-view.mjs'],
  ['class PlaybackView', 'playback-view.mjs'],
  ['class SkinView', 'skin-view.mjs'],
  ['class PlaybackControlsView', 'playback-controls-view.mjs'],
  ['class VisualSettingsView', 'visual-settings-view.mjs'],
  ['function findSong(', 'library.mjs'],
  ['function findSongByPath(', 'library.mjs'],
  ['function filteredSongs(', 'library.mjs'],
];

for (const [needle, owner] of ownedByModules) {
  assert.equal(main.includes(needle), false, `main.js must not own ${needle}; use ${owner}`);
}

for (const module of ['library.mjs', 'audio.mjs', 'skin.mjs', 'viewer.mjs', 'timeline.mjs', 'options.mjs', 'url.mjs', 'loop.mjs', 'transport.mjs', 'keyboard.mjs', 'files.mjs']) {
  assert.equal(read(module).includes('document'), false, `${module} must remain DOM-free`);
}

for (const module of ['library.mjs', 'audio.mjs', 'skin.mjs', 'viewer.mjs', 'timeline.mjs', 'options.mjs', 'url.mjs', 'loop.mjs', 'transport.mjs', 'detail.mjs', 'cards.mjs', 'keyboard.mjs', 'timeline-view.mjs', 'library-view.mjs', 'audio-view.mjs', 'options-view.mjs', 'layout-view.mjs', 'file-input-view.mjs', 'playback-view.mjs', 'skin-view.mjs', 'playback-controls-view.mjs', 'visual-settings-view.mjs']) {
  assert.equal(main.includes(`from './${module}'`), true, `main.js must import ${module}`);
}

assert.equal(read('detail.mjs').includes("from './difficulty.mjs'"), true, 'detail.mjs must use difficulty.mjs');
assert.equal(read('cards.mjs').includes("from './difficulty.mjs'"), true, 'cards.mjs must use difficulty.mjs');
assert.equal(main.includes("event.key.toLowerCase()"), false, 'main.js must use keyboard.keyboardShortcut');
assert.equal(main.includes("['b', 'm', 'h', 'w']"), false, 'main.js must use keyboard difficulty mapping');
assert.equal(main.includes('file.type.startsWith'), false, 'main.js must use files.isAudioFile');
assert.equal(main.includes("endsWith('.json')"), false, 'main.js must use files.droppedFiles');
for (const needle of ['function sizeTimeline(', 'function drawTimeline(', 'function timelineTime(', 'function updateTimelineTip(']) {
  assert.equal(main.includes(needle), false, `main.js must use timeline-view.TimelineView for ${needle}`);
}
assert.equal(read('timeline-view.mjs').includes("from './timeline.mjs'"), true, 'timeline-view.mjs must use timeline.mjs');

for (const needle of [
  'const MODES =',
  'function readOptions(',
  'function parseSeed(',
  'function parseMode(',
  'function normalizeMode(',
  'seedText',
]) {
  assert.equal(main.includes(needle), false, `main.js must not own ${needle}; use options.mjs`);
}

assert.equal(main.includes('new AudioContext'), false, 'main.js must not construct WebAudio contexts');
assert.equal(main.includes('createBufferSource'), false, 'main.js must not create WebAudio sources');
assert.equal(main.includes('decodeAudioData'), false, 'main.js must not decode WebAudio buffers');
assert.equal(main.includes('fetch('), false, 'main.js must not own resource reads');
assert.equal(main.includes('Math.floor(state.time * 60'), false, 'main.js must use timeline.frameAtTime');
assert.equal(main.includes('Math.floor(time * 60'), false, 'main.js must use timeline.frameAtTime');
assert.equal(main.includes('URLSearchParams'), false, 'main.js must use url.parseViewerUrl');
assert.equal(main.includes('new URL('), false, 'main.js must use url.songUrl');
assert.equal(main.includes('state.time + 0.05'), false, 'main.js must use loop.cycleLoop');
assert.equal(main.includes('lo + 0.01'), false, 'main.js must use loop.normalizeLoop');
assert.equal(main.includes('clamp((now - last) / 1000'), false, 'main.js must use transport.advanceClock');
assert.equal(main.includes('else if (state.time >= state.end)'), false, 'main.js must use transport.resolveBoundary');
assert.equal(main.includes('catalog.filtered('), false, 'main.js must use library-view.LibraryView');
assert.equal(main.includes('createDocumentFragment'), false, 'main.js must use library-view.LibraryView');
assert.equal(main.includes('.song[data-song='), false, 'main.js must use library-view.LibraryView');
assert.equal(main.includes('function populateSfxSets('), false, 'main.js must use audio-view.AudioView');
assert.equal(main.includes("audio.loadSfxSet("), false, 'main.js must use audio-view.AudioView');
assert.equal(main.includes('function readOptionsFromControls('), false, 'main.js must use options-view.OptionsView');
assert.equal(main.includes('crypto.getRandomValues('), false, 'main.js must use options-view.OptionsView');
assert.equal(main.includes('document.body.classList.toggle'), false, 'main.js must use layout-view.LayoutView');
assert.equal(main.includes("style.setProperty('--tp-push'"), false, 'main.js must use layout-view.LayoutView');
assert.equal(main.includes("window.addEventListener('drop'"), false, 'main.js must use file-input-view.FileInputView');
assert.equal(read('file-input-view.mjs').includes("from './files.mjs'"), true, 'file-input-view.mjs must use files.mjs');
assert.equal(main.includes('function loadSkin('), false, 'main.js must use skin-view.SkinView');
assert.equal(main.includes('function softenCardSelect('), false, 'main.js must use skin-view.SkinView');
assert.equal(main.includes('createImageBitmap('), false, 'main.js must use skin-view.SkinView');
assert.equal(main.includes('skinCatalog.readAtlas('), false, 'main.js must use skin-view.SkinView');
assert.equal(main.includes('skinCatalog.readUi('), false, 'main.js must use skin-view.SkinView');
assert.equal(main.includes("'--card-select-url'"), false, 'main.js must use skin-view.SkinView');
assert.equal(read('skin-view.mjs').includes("from './skin.mjs'"), false, 'skin-view.mjs must use injected SkinCatalog');
assert.equal(main.includes('pointerdown'), false, 'main.js must use playback-controls-view.PlaybackControlsView');
assert.equal(main.includes('state.wasPlaying'), false, 'main.js must use playback-controls-view.PlaybackControlsView');
assert.equal(main.includes('state.timelineDragging'), false, 'main.js must use playback-controls-view.PlaybackControlsView');
assert.equal(main.includes("$('speed').value"), false, 'main.js must use playback-controls-view.PlaybackControlsView for speed control writeback');
assert.equal(main.includes("'.cseg-btn[data-fx]'"), false, 'main.js must use visual-settings-view.VisualSettingsView');
assert.equal(main.includes('setObjectScale(1 +'), false, 'main.js must use visual-settings-view.VisualSettingsView');
assert.equal(main.includes('setMultiFxClassic('), false, 'main.js must use visual-settings-view.VisualSettingsView');
assert.equal(main.includes("$('modeBadge').textContent"), false, 'main.js must use playback-view.PlaybackView');
assert.equal(main.includes('function formatTime('), false, 'main.js must use playback-view.PlaybackView');
assert.equal(main.includes('function formatClock('), false, 'main.js must use playback-view.PlaybackView');
assert.equal(main.includes('function updateInfo('), false, 'main.js must use playback-view.PlaybackView');
assert.equal(main.includes("$('hudFps').textContent"), false, 'main.js must use playback-view.PlaybackView for fps projection');
assert.equal(main.includes("$('empty').classList"), false, 'main.js must use playback-view.PlaybackView for empty-hint toggling');
assert.equal(main.includes("$('librarySource').textContent"), false, 'main.js must use library-view.LibraryView for catalog summary');
assert.equal(main.includes("$('libraryStats').textContent"), false, 'main.js must use library-view.LibraryView for catalog summary');
for (const needle of ['function renderDetail(', 'function difasKey(', 'function difDigits(', 'function fillDetailBpm(', 'function songRow(', 'function updateCard(', 'function displayDiff(']) {
  assert.equal(main.includes(needle), false, `main.js must use detail.DetailView for ${needle}`);
}
assert.equal(main.includes('class DetailView'), false, 'main.js must not own detail rendering');
console.log('viewer architecture boundary tests passed');
