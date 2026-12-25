import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (file) => fs.readFileSync(path.join(root, 'www', file), 'utf8');
const main = read('main.js');

// Shell operations grouped by the module that implements them.
const ownedByModules = {
  'library': [
    '/api/library', '/api/charts', '/library/audio/', '/library/sfx/',
    'function availableDiffs', 'function preferredDiff', 'function resolveDiff',
    'function cycleBrowseDiff', 'function findSong(', 'function findSongByPath(',
    'function filteredSongs(', 'fetch(',
  ],
  'skin': [
    '/skin/atlas.json', '/skin/atlas.png', '/skin/ui/',
  ],
  'audio': [
    'audioBuffer', 'audioSource', 'audioCtx', 'masterGain', 'sfxBuffers', 'sfxToken',
    'sfxLoading', 'new AudioContext', 'createBufferSource', 'decodeAudioData',
  ],
  'viewer': [
    'state_json', 'loaded_json', 'debug_json', 'diagnostics_json', 'timeline_json',
    'events_json', 'events_packed', 'nightcore_schedule_packed', 'set_chart', 'set_options', 'set_mods',
  ],
  'timeline': [
    'function densityFromChart', 'function frameAtTime', 'function timeAtX',
    'function xAtTime', 'Math.floor(state.time * 60', 'Math.floor(time * 60',
  ],
  'url': [
    'function parseViewerUrl', 'function songUrl', 'URLSearchParams', 'new URL(',
  ],
  'loop': [
    'function cycleLoop', 'function normalizeLoop', 'state.time + 0.05', 'lo + 0.01',
  ],
  'transport': [
    'function advanceClock', 'function resolveBoundary', 'clamp((now - last) / 1000',
    'else if (state.time >= state.end)',
  ],
  'detail': [
    'class DetailView', 'function renderDetail(', 'function difasKey(',
    'function difDigits(', 'function fillDetailBpm(', 'function songRow(',
    'function updateCard(', 'function displayDiff(',
  ],
  'difficulty': [
    'function createDifficultyDigits', 'function difficultyFamily',
  ],
  'cards': [
    'class SongCardView', 'function displayedDiff',
  ],
  'keyboard': [
    'function keyboardShortcut', 'event.key.toLowerCase()', "['b', 'm', 'h', 'w']",
  ],
  'files': [
    'function hasFilePayload', 'function isAudioFile', 'function droppedFiles',
    'file.type.startsWith', "endsWith('.json')",
  ],
  'timeline-view': [
    'class TimelineView', 'function sizeTimeline(', 'function drawTimeline(',
    'function timelineTime(', 'function updateTimelineTip(',
  ],
  'library-view': [
    'function normalizeFilters', 'class LibraryView', 'catalog.filtered(',
    'createDocumentFragment', '.song[data-song=', "$('librarySource').textContent",
    "$('libraryStats').textContent",
  ],
  'audio-view': [
    'class AudioView', 'function populateSfxSets(', 'audio.loadSfxSet(',
  ],
  'options-view': [
    'class OptionsView', 'function readOptionsFromControls(', 'crypto.getRandomValues(',
  ],
  'layout-view': [
    'class LayoutView', 'document.body.classList.toggle', "style.setProperty('--tp-push'",
  ],
  'file-input-view': [
    'class FileInputView', "window.addEventListener('drop'",
  ],
  'playback-view': [
    'function formatTime', 'function formatClock', 'class PlaybackView',
    "$('modeBadge').textContent", 'function formatTime(', 'function formatClock(',
    'function updateInfo(', "$('hudFps').textContent", "$('empty').classList",
  ],
  'skin-view': [
    'class SkinView', 'function loadSkin(', 'function softenCardSelect(',
    'createImageBitmap(', 'skinCatalog.readAtlas(', 'skinCatalog.readUi(',
    "'--card-select-url'",
  ],
  'playback-controls-view': [
    'class PlaybackControlsView', 'pointerdown', 'state.wasPlaying',
    'state.timelineDragging', "$('speed').value",
  ],
  'visual-settings-view': [
    'class VisualSettingsView', "'.cseg-btn[data-fx]'", 'setObjectScale(1 +',
    'setMultiFxClassic(',
  ],
  'options': [
    'const MODES =', 'function readOptions(', 'function parseSeed(',
    'function parseMode(', 'function normalizeMode(', 'seedText',
  ],
  'mods': [
    'const MODS =', 'function toggleMod(', 'class TempoMap', 'wsolaStretchChannels(',
  ],
  'mods-view': [
    'class ModsView', 'mod-group', 'mod-chip', 'buildGrid(', 'renderRateControls(',
  ],
};
for (const [owner, expressions] of Object.entries(ownedByModules)) {
  for (const expression of expressions) {
    assert.equal(main.includes(expression), false, `main.js must use ${owner}.mjs for ${expression}`);
  }
}

assert.equal(main.includes('state.viewer.eventsPacked('), true, 'judgement polling uses the packed path');
assert.equal(main.includes('audio.playEvents('), true, 'judgement polling batches SFX');
assert.equal(main.includes("$('analyzeChart').addEventListener"), false, 'analysis click handling belongs to analysis.mjs');

for (const module of ['library.mjs', 'audio.mjs', 'skin.mjs', 'viewer.mjs', 'timeline.mjs', 'options.mjs', 'url.mjs', 'loop.mjs', 'transport.mjs', 'keyboard.mjs', 'files.mjs', 'i18n.mjs', 'mods.mjs']) {
  assert.equal(read(module).includes('document'), false, `${module} must remain DOM-free`);
}

for (const module of ['library.mjs', 'audio.mjs', 'skin.mjs', 'viewer.mjs', 'timeline.mjs', 'analysis.mjs', 'options.mjs', 'url.mjs', 'loop.mjs', 'transport.mjs', 'detail.mjs', 'cards.mjs', 'keyboard.mjs', 'timeline-view.mjs', 'library-view.mjs', 'audio-view.mjs', 'timing-view.mjs', 'options-view.mjs', 'mods-view.mjs', 'layout-view.mjs', 'file-input-view.mjs', 'playback-view.mjs', 'skin-view.mjs', 'playback-controls-view.mjs', 'visual-settings-view.mjs', 'i18n.mjs', 'i18n-view.mjs']) {
  assert.equal(main.includes(`from './${module}'`), true, `main.js must import ${module}`);
}

assert.equal(read('detail.mjs').includes("from './difficulty.mjs'"), true, 'detail.mjs must use difficulty.mjs');
assert.equal(read('cards.mjs').includes("from './difficulty.mjs'"), true, 'cards.mjs must use difficulty.mjs');
assert.equal(read('timeline-view.mjs').includes("from './timeline.mjs'"), true, 'timeline-view.mjs must use timeline.mjs');
assert.equal(read('file-input-view.mjs').includes("from './files.mjs'"), true, 'file-input-view.mjs must use files.mjs');
assert.equal(read('skin-view.mjs').includes("from './skin.mjs'"), false, 'skin-view.mjs must use injected SkinCatalog');
assert.equal(read('mods-view.mjs').includes("from './mods.mjs'"), true, 'mods-view.mjs must use mods.mjs');
console.log('viewer architecture boundary tests passed');
