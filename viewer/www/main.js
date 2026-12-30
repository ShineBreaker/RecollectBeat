// RecollectBeat Viewer front end.
//
// The Rust/wasm side owns chart parsing, the runtime table, the 60 Hz stepping, the judgement and
// the wgpu draw. This file coordinates the platform clock, playback workflow and page-level DOM:
//
// performance.now or audio.currentTime -> viewer.advance(time)
//
// The viewer never counts render frames. Changing the display refresh rate changes how often the
// same time is sampled, not which logic step is reached.

import init, {
  builtin_card_touch,
  CollectionVisibility,
  create_viewer,
  FeatureToggle,
  HitStyleChoice,
  MultiFxChoice,
  OpponentVisibilityChoice,
  resolve_skin,
  SkinCompiler,
  solve_layout,
} from './pkg/rbviewer.js';
import { SkinSelector } from './skin-selector.mjs';
import { GameplayHud } from './gameplay-hud.mjs';
import {
  cycleBrowseDiff,
  DIFF_NAMES,
  LibraryCatalog,
  coverUrl,
  resolveDiff,
} from './library.mjs';
import { AudioEngine } from './audio.mjs';
import { SkinCatalog, uiUrl } from './skin.mjs';
import { DetailView } from './detail.mjs';
import { SongCardView } from './cards.mjs';
import { keyboardShortcut } from './keyboard.mjs';
import { ViewerBridge } from './viewer.mjs';
import { bindPlayfieldInput } from './playfield-input.mjs';
import { densityFromChart, frameAtTime } from './timeline.mjs';
import { cycleLoop, normalizeLoop } from './loop.mjs';
import { advanceClock, resolveBoundary } from './transport.mjs';
import { parseViewerUrl, songUrl } from './url.mjs';
import { TimelineView } from './timeline-view.mjs';
import { LibraryView } from './library-view.mjs';
import { AudioView } from './audio-view.mjs';
import { TimingRunState, TimingView } from './timing-view.mjs';
import { legacyFallMod, normalizeFallMode, normalizeGauge, normalizeMode } from './options.mjs';
import { OptionsView } from './options-view.mjs';
import {
  TempoMap,
  createModState,
  fromModsSnapshot,
  parseModsUrlParam,
  toModsSnapshot,
  toggleMod,
} from './mods.mjs';
import { ModsView } from './mods-view.mjs';
import { LayoutView } from './layout-view.mjs';
import { FileInputView } from './file-input-view.mjs';
import { classifyEntries, importFromFiles } from './importer.mjs';
import { ImportStore } from './import-store.mjs';
import { PlaybackView, formatClock } from './playback-view.mjs';
import { CardSelection } from './card-selection.mjs';
import { CardColumns } from './card-columns.mjs';
import { SkinView } from './skin-view.mjs';
import { PlaybackControlsView } from './playback-controls-view.mjs';
import { VisualSettingsView } from './visual-settings-view.mjs';
import { errorDescriptor, t } from './i18n.mjs';
import { I18nView } from './i18n-view.mjs';
import { bindAnalysis } from './analysis.mjs';

const $ = (id) => document.getElementById(id);
// 与 style.css 的移动端断点一致: 该宽度以下曲库是全屏覆盖抽屉,载入谱面后自动收起
const mobileQuery = window.matchMedia('(max-width: 900px)');
const catalog = new LibraryCatalog();
const audio = new AudioEngine(catalog);
const skinCatalog = new SkinCatalog();
let analysisFinished = () => {};
let replayEvents = null;
let replayIndex = 0;
let recordedInputs = [];
let inputOverflow = false;
let replaying = false;
const importStore = new ImportStore();
let storedImports = null;
let modState = createModState();

const state = {
  viewer: null,
  loaded: null,
  hud: null,
  chartJson: null,
  selection: null,
  browse: null,
  trackMeta: null,
  density: null,
  playing: false,
  starting: false,
  audioPending: false,
  audioLoadToken: 0,
  audioPendingOwners: new Set(),
  songLoadToken: 0,
  clockToken: 0,
  seeking: false,
  time: 0,
  first: 0,
  end: 1,
  speed: 1,
  tempo: TempoMap.identity(),
  lastNow: 0,
  fps: 0,
  fpsAt: 0,
  frames: 0,
  hudAt: 0,
  useSongAudio: true,
  useSfx: true,
  eventCursor: null,
  ab: { a: null, b: null },
  hoverTime: null,
  lastRenderedTime: null,
  lastTimelineTime: null,
  lastDiagnostics: null,
  lastReportedDiagnostic: '',
  diagnosticsAt: -Infinity,
};

// The HUD is a diagnostic readout; 4 Hz keeps its DOM writes out of the render budget while the
// in-game score and combo stay on the canvas at full frame rate.
const HUD_INTERVAL_MS = 250;
const DIAGNOSTICS_INTERVAL_MS = 1000;

// Reused by the render loop so per-frame clock, boundary and timeline reads do not allocate.
const clockFields = { time: 0, lastNow: 0, now: 0, speed: 1, audioTime: null, tempo: null };
const clockResult = { time: 0, lastNow: 0 };
const boundaryFields = { time: 0, first: 0, end: 0, loop: null };
const boundaryResult = { time: 0, action: 'continue' };
const timelineSnapshot = {
  loaded: false,
  density: null,
  first: 0,
  end: 1,
  time: 0,
  ab: state.ab,
  hoverTime: null,
  timelineDragging: false,
};

const playbackView = new PlaybackView({
  diffNames: DIFF_NAMES,
  elements: {
    playPause: $('playPause'),
    restart: $('restart'),
    stop: $('stop'),
    abLoop: $('abLoop'),
    timeLabel: $('timeLabel'),
    timelineStats: $('timelineStats'),
    showOpponent: $('showOpponent'),
    runToEnd: $('runToEnd'),
    modeBadge: $('modeBadge'),
    modeHint: $('modeHint'),
    trackTitle: $('trackTitle'),
    trackSub: $('trackSub'),
    hudTrack: $('hudTrack'),
    hudFps: $('hudFps'),
    empty: $('empty'),
    chartInfo: $('chartInfo'),
    type4Warn: $('type4Warn'),
    hudTime: $('hudTime'),
    hudSub: $('hudSub'),
    hudNotes: $('hudNotes'),
    hash: $('hash'),
    events: $('events'),
    status: $('status'),
  },
});

const runState = new TimingRunState();
const audioView = new AudioView({
  audio,
  catalog,
  controls: {
    useSongAudio: $('useSongAudio'),
    useSfx: $('useSfx'),
    sfxSet: $('sfxSet'),
    audioFile: $('audioFile'),
    clearAudio: $('clearAudio'),
    audioOffset: $('audioOffset'),
    audioOffsetReset: $('audioOffsetReset'),
    volume: $('volume'),
    volumeValue: $('volumeValue'),
    audioHint: $('audioHint'),
  },
  getPlayback: () => ({ time: state.time, speed: state.speed, playing: state.playing }),
  onSongAudioChange: (enabled) => {
    state.useSongAudio = enabled;
    if (!enabled) {
      // Closing song audio cancels every in-flight decode gate immediately; old load promises
      // must not keep blocking play after the user turned audio off.
      clearAudioPending();
      audio.clear();
    }
    if (enabled) {
      const song = state.selection ? catalog.findSong(state.selection.id) : null;
      if (song?.audio && song?.dir) {
        // Enabling audio while not playing must also gate startClock until the decode finishes.
        const token = !state.playing ? beginAudioPending() : null;
        Promise.resolve(loadSongAudio(song)).finally(() => {
          if (token !== null) endAudioPending(token);
        });
      }
    }
  },
  onSfxChange: (enabled) => {
    state.useSfx = enabled;
    audio.setSfxEnabled(enabled);
    if (enabled) {
      const set = audio.sfxSetName();
      audio.ensureSfxLoaded(enabled, set, catalog.sfxManifest?.sets?.[set]);
      ensureSfxSchedule();
      audio.resetSfxSchedule(state.time, state.playing, state.speed);
    }
  },
  onAudioFile: loadAudioFile,
  onStatus: setStatus,
  onOffsetChange: (ms) => {
    // Any live offset change against the run baseline marks the whole run mixed_offset and
    // disables calibration; the panel can still surface its explicit Apply confirmation.
    runState.noteOffsetChange(ms, {
      live:
        Boolean(state.loaded) &&
        runState.runStarted &&
        (state.playing || state.time < state.end - 1e-6),
    });
    updateHud();
  },
});
const timingView = new TimingView({
  controls: {
    hudTiming: $('hudTiming'),
    showTiming: $('showTiming'),
    calibrationBody: $('timingCalibrationBody'),
    calibrationStatus: $('timingCalibrationStatus'),
    calibrationSuggestion: $('timingCalibrationSuggestion'),
    applySuggestion: $('timingApplyOffset'),
    dismissSuggestion: $('timingDismissSuggestion'),
  },
  getOffsetMs: () => audioView.offsetMs(),
  getRunOffsetMs: () => runState.runOffsetMs,
  getCalibration: () =>
    runState.runStarted
      ? state.viewer?.calibration(runState.audioDriven, runState.contaminated) ?? null
      : null,
  getRunStarted: () => runState.runStarted,
  onApplyOffset: (ms) => audioView.setOffsetMs(ms, { source: 'calibration' }),
  onShowTimingChange: () => updateHud(),
});
audio.subscribe((event) => {
  let samples = Number(state.hud?.timing?.samples ?? 0);
  if (event.type === 'source' && event.reason === 'natural') {
    try {
      const exact = state.viewer?.state()?.game?.timing?.samples;
      if (Number.isFinite(exact)) samples = exact;
    } catch {
      // Fall back to the last HUD summary sample count.
    }
  }
  runState.noteAudioEvent(event, {
    playing: state.playing,
    stateTime: state.time,
    samples,
  });
  updateHud();
});
const optionsView = new OptionsView({
  controls: {
    mode: $('mode'),
    playerSide: $('playerSide'),
    showOpponent: $('showOpponent'),
    hiSpeed: $('hiSpeed'),
    gauge: $('gaugeMode'),
    seed: $('seed'),
    reroll: $('reroll'),
    useSkin: $('useSkin'),
  },
  onOptionsChange: () => applyOptions(),
  onSkinChange: enabled => skins.run(() => skins.enable(enabled)).catch(skinError),
});
const modsView = new ModsView({
  controls: {
    grid: $('modsGrid'),
    summary: $('modsSummary'),
    multiplier: $('modsMultiplier'),
    unranked: $('modsUnranked'),
    clear: $('modsClear'),
    swapNote: $('modsSwapNote'),
    detail: $('modsDetail'),
    rateControls: $('modsRateControls'),
    hud: $('hudMods'),
  },
  initialState: modState,
  onModsChange: (nextState) => applyMods(nextState),
});
const columns = new CardColumns($('songList'));
const cardSelection = new CardSelection(create_viewer, builtin_card_touch, columns);
const skinView = new SkinView({
  cardSelection,
  catalog: skinCatalog,
  elements: {
    badge: $('skinBadge'),
    stats: $('skinStats'),
  },
  getViewer: () => state.viewer,
  onSkinReady: () => {},
  onStatus: setStatus,
});
const gameplayHud = new GameplayHud($('gameplayHud'), solve_layout);
const skins = new SkinSelector({
  store: importStore, view: skinView, audio, hud: gameplayHud,
  select: $('skinPreset'), toggle: $('useSkin'),
  resolve: resolve_skin, solve: solve_layout, Compiler: SkinCompiler,
  changed() {
    optionsView.refreshSkinTooltip(skinView.hasArcade());
    visualSettingsView.syncAnimStyles(skinView.animationArchiveNames());
    const loaded = state.viewer?.loaded();
    if (loaded?.loaded && loaded.first_time !== state.first) {
      // A selected READY movie can change the negative transport span.
      const moved = loaded.time !== state.time;
      applyLoaded(loaded);
      if (moved) seekTo(loaded.time);
    } else timelineView.draw();
    audio.resetSfxSchedule(state.time, state.playing, state.speed);
  },
});
function skinError(error) {
  setStatus('error.import_failed', { reason: errorDescriptor(error) }, true, true);
}
const layoutView = new LayoutView({
  controls: {
    settingsToggle: $('settingsToggle'),
    settingsClose: $('settingsClose'),
    settingsOverlay: $('settingsOverlay'),
    libraryToggle: $('libraryToggle'),
    libraryClose: $('libraryClose'),
    libraryTab: $('libraryTab'),
    transportClose: $('transportClose'),
    transportTab: $('transportTab'),
    transport: $('transport'),
  },
});
const fileInputView = new FileInputView({
  controls: {
    openChart: $('openChart'),
    chartFile: $('chartFile'),
    openImport: $('openImport'),
    importZip: $('importZip'),
    openImportDir: $('openImportDir'),
    importDir: $('importDir'),
    dragOverlay: $('dragOverlay'),
  },
  onChartFile: loadLocalChartFile,
  onAudioFile: loadAudioFile,
  onImportFiles: (input) => handleImportInput(input),
});

const cardView = new SongCardView({ coverUrl, uiUrl });
const libraryView = new LibraryView({
  columns,
  catalog,
  cardView,
  onMarkSelection: row => cardSelection.attach(row),
  list: $('songList'),
  empty: $('libraryEmpty'),
  count: $('libraryCount'),
  controls: {
    search: $('search'),
    tag: $('tagFilter'),
    diff: $('diffFilter'),
    sort: $('sort'),
    reset: $('resetFilters'),
  },
  summary: {
    source: $('librarySource'),
    stats: $('libraryStats'),
  },
  getBrowse: () => state.browse,
  getSelection: () => state.selection,
  onSelect: selectBrowse,
  onDecide: decidePlay,
});

const detailView = new DetailView({
  catalog,
  coverUrl,
  uiUrl,
  diffNames: DIFF_NAMES,
  getBrowse: () => state.browse,
  getLoaded: () => state.loaded,
  getTrackMeta: () => state.trackMeta,
  onBrowseChange: (browse) => {
    state.browse = browse;
    libraryView.syncSelection(browse.id);
    detailView.render();
  },
  onDecide: decidePlay,
});

function readTimelineSnapshot() {
  timelineSnapshot.loaded = Boolean(state.loaded);
  timelineSnapshot.density = state.density;
  timelineSnapshot.first = state.first;
  timelineSnapshot.end = state.end;
  timelineSnapshot.time = state.time;
  timelineSnapshot.ab = state.ab;
  timelineSnapshot.hoverTime = state.hoverTime;
  timelineSnapshot.timelineDragging = playbackControlsView.isDragging();
  return timelineSnapshot;
}

const timelineView = new TimelineView({
  canvas: $('timeline'),
  wrap: $('timelineWrap'),
  tip: $('timelineTip'),
  getSnapshot: readTimelineSnapshot,
  setHoverTime: (time) => {
    state.hoverTime = time;
  },
  formatClock,
  onResize: () => {
    state.lastTimelineTime = null;
  },
});
const playbackControlsView = new PlaybackControlsView({
  controls: {
    playPause: $('playPause'),
    restart: $('restart'),
    stop: $('stop'),
    abLoop: $('abLoop'),
    speed: $('speed'),
    timelineWrap: $('timelineWrap'),
    decide: $('decide'),
    runToEnd: $('runToEnd'),
  },
  timeline: timelineView,
  getState: () => ({
    loaded: Boolean(state.loaded),
    playing: state.playing,
    first: state.first,
    canPlay: Boolean(state.loaded) && !state.audioPending,
  }),
  onOpenChart: () => fileInputView.openChart(),
  onPlay: startClock,
  onPause: stopClock,
  onSeek: seekTo,
  onSetSpeed: setSpeed,
  onCycleAb: cycleAb,
  onDecide: decidePlay,
  onRunToEnd: runToEnd,
});
const visualSettingsView = new VisualSettingsView({
  controls: {
    objectSize: $('objectSize'),
    objectSizeValue: $('objectSizeValue'),
    backgroundStyle: $('backgroundStyle'),
    frameStyle: $('frameStyle'),
    backgroundStyleHint: $('backgroundStyleHint'),
    frameStyleHint: $('frameStyleHint'),
    judgeAreaOverlay: $('judgeAreaOverlay'),
    hitStyleLower: $('hitStyleLower'),
    hitStyleUpper: $('hitStyleUpper'),
    tiltTrack: $('tiltTrack'),
    trackTiltDeg: $('trackTiltDeg'),
    trackTiltDegValue: $('trackTiltDegValue'),
    laneCoverPercent: $('laneCoverPercent'),
    laneCoverPercentValue: $('laneCoverPercentValue'),
    sceneScale: $('sceneScale'),
    sceneScaleValue: $('sceneScaleValue'),
  },
  getViewer: () => state.viewer,
});
const i18nView = new I18nView({
  select: $('language'),
  onChange: () => refreshLocalizedUi(),
});

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
let resetPlayfieldInput;
let libraryReady = false;
let lastStatus = null;

function setStatus(key, params = {}, error = false, hold = false) {
  lastStatus = { key, params, error, hold };
  playbackView.setStatus(statusText(lastStatus), error, hold);
}

function refreshStatus() {
  if (lastStatus) playbackView.refreshStatus(statusText(lastStatus), lastStatus.error);
}

function resolveLocalizedValue(value) {
  if (!value || typeof value !== 'object') return value;
  if (typeof value.i18nKey === 'string') {
    return t(value.i18nKey, resolveLocalizedParams(value.i18nParams ?? {}));
  }
  if (value instanceof Error) return value.message;
  return value;
}

function resolveLocalizedParams(params = {}) {
  const resolved = {};
  for (const [name, value] of Object.entries(params ?? {})) {
    resolved[name] = resolveLocalizedValue(value);
  }
  return resolved;
}

function statusText(entry) {
  const params = resolveLocalizedParams(entry.params);
  if (entry.key === 'status.imported' || entry.key === 'status.imported_errors') {
    const parts = [];
    if (entry.params.packages > 0) parts.push(t('import.result_packages', { count: entry.params.packages }));
    if (entry.params.skin > 0) parts.push(t('import.result_skin_files', { count: entry.params.skin }));
    if (entry.params.sfx > 0) parts.push(t('import.result_sfx_files', { count: entry.params.sfx }));
    const list = parts.length > 0 ? parts.join(t('import.list_separator')) : t('import.parts_none');
    if (entry.key === 'status.imported') return t(entry.key, { parts: list });
    return t(entry.key, {
      parts: list,
      count: entry.params.errors,
      reason: params.reason,
    });
  }
  return t(entry.key, params);
}

function refreshLocalizedUi() {
  if (!libraryReady) {
    libraryView.showLoading();
  } else {
    libraryView.updateCatalogSummary(catalog.snapshot());
    libraryView.render();
  }
  detailView.render();
  updateModeUi();
  updateTrackLabel();
  if (state.loaded) playbackView.updateInfo(state.loaded);
  updateHud();
  updateTransport();
  timelineView.hideTip();
  audioView.populateSfxSets();
  timingView.refreshLocalized();
  modsView.refreshLocalized();
  optionsView.refreshSkinTooltip(skinView.hasArcade());
  visualSettingsView.syncAnimStyles(skinView.animationArchiveNames());
  skinView.refreshLabels();
  skins.refresh();
  refreshStatus();
  layoutView.measure();
}

main().catch(showBootError);

async function main() {
  i18nView.start();
  $('backend').textContent = t('status.renderer_loading');
  libraryView.showLoading();
  updateModeUi();
  detailView.render();
  updateHud();
  updateTrackLabel();
  updateTransport();
  audioView.initializeHint();
  audioView.start();
  timingView.start();
  skinView.initializeLabels();
  sizeCanvas();
  // Create the context before wgpu so the browser honours the game-oriented attributes.
  // `desynchronized` is a hint that may be ignored; the renderer still presents through rAF.
  const context = $('canvas').getContext('webgl2', {
    alpha: false,
    antialias: false,
    depth: false,
    stencil: false,
    desynchronized: true,
    powerPreference: 'high-performance',
    preserveDrawingBuffer: false,
  });
  if (!context) {
    showBootError(new Error(t('boot.webgl2_unsupported')));
    return;
  }
  let wasm;
  try {
    wasm = await init();
  } catch (error) {
    showBootError(new Error(t('boot.wasm_failed', { reason: errorDescriptor(error) })));
    return;
  }

  let rawViewer;
  try {
    rawViewer = await create_viewer($('canvas'));
  } catch (error) {
    showBootError(error);
    return;
  }
  const viewer = new ViewerBridge(rawViewer, {
    CollectionVisibility,
    FeatureToggle,
    HitStyleChoice,
    MultiFxChoice,
    OpponentVisibilityChoice,
  });
  viewer.memory = wasm.memory;
  skins.edge = Math.min(4096, context.getParameter(context.MAX_TEXTURE_SIZE));
  state.viewer = viewer;
  analysisFinished = bindAnalysis({
    viewer,
    catalog,
    getBrowse: () => state.browse,
    getLoadedPath: () => state.trackMeta?.path,
    loadSong,
    replay: async (path, diff, run) => {
      const match = catalog.findSongByPath(path);
      if (!match) return;
      const events = Array.isArray(run?.inputs) ? run.inputs : [];
      stopClock();
      let current = null;
      try {
        current = optionsView.read();
      } catch {
        current = null;
      }
      const seed = Number.isFinite(run?.seed)
        ? '0x' + (Number(run.seed) >>> 0).toString(16).padStart(8, '0')
        : current?.seed;
      optionsView.setValues({
        mode: 'game',
        ...(seed != null ? { seed } : {}),
        ...(Number.isInteger(run?.playerSide) ? { side: run.playerSide } : {}),
        ...(typeof run?.showOpponent === 'boolean' ? { opponent: run.showOpponent } : {}),
        ...(Number.isFinite(run?.hiSpeed) ? { hiSpeed: run.hiSpeed } : {}),
        ...(typeof run?.gauge === 'string' ? { gauge: run.gauge } : {}),
      });
      const restoredMods = run?.mods ? fromModsSnapshot(run.mods, modState) : createModState();
      await applyOptions();
      applyMods(restoredMods);
      const loaded = await loadSong(match.song, diff);
      if (!loaded) return;
      applyMods(restoredMods);
      replaying = true;
      replayEvents = events;
      replayIndex = 0;
      startClock();
    },
    jump: seconds => seekTo(seconds),
  });
  $('backend').textContent = viewer.backend();
  $('backend').title = viewer.backend();

  new ResizeObserver(sizeCanvas).observe($('viewport'));
  new ResizeObserver(() => timelineView.resize()).observe($('timelineWrap'));
  new ResizeObserver(() => layoutView.measure()).observe($('transport'));
  sizeCanvas();
  timelineView.resize();
  layoutView.measure();
  bindUi();
  updateModeUi();
  detailView.render();
  storedImports = await importStore.load().catch(() => null);
  if (storedImports) catalog.setImportedSfx(storedImports.sfx);
  await skins.run(() => skins.restore(storedImports)).catch(skinError);
  cardSelection.select(skins.enabled);
  await initLibrary();
  await applyOptions();

  window.__rbViewer = {
    get ready() {
      return state.viewer !== null;
    },
    backend: () => state.viewer.backend(),
    state: () => state.viewer.state(),
    loaded: () => state.viewer.loaded(),
    debug: () => state.viewer.debug(),
    diagnostics: () => state.viewer.diagnostics(),
    runToEnd: () => state.viewer.runToEnd(),
    metrics: () => ({
      fps: state.fps,
      frames: state.frames,
      lastRenderedTime: state.lastRenderedTime,
      diagnostics: state.lastDiagnostics,
    }),
    async loadChartText(text, name) {
      return loadChartText(text, name);
    },
    clearChart() {
      return clearChart();
    },
    async loadChartPath(path) {
      return loadChartFromPath(path);
    },
    async loadSong(id, diff) {
      const song = catalog.findSong(id);
      if (!song) throw new Error(`unknown song ${id}`);
      return loadSong(song, diff);
    },
    async setOptions(seedHex, side, opponent, mode, hiSpeed, gauge, fallMode) {
      const values = { seed: seedHex, side, opponent, mode: normalizeMode(mode) };
      if (hiSpeed != null) {
        const hs = Number(hiSpeed);
        if (Number.isFinite(hs) && hs >= 1 && hs <= 3) values.hiSpeed = hs;
      }
      if (gauge != null) values.gauge = normalizeGauge(gauge);
      optionsView.setValues(values);
      const loaded = await applyOptions();
      if (fallMode != null) {
        const wantStraightFall = normalizeFallMode(fallMode) === 'vertical';
        if (modState.enabled.has('straight_fall') !== wantStraightFall) {
          return applyMods(toggleMod(modState, 'straight_fall').state);
        }
      }
      return loaded;
    },
    setTime(t) {
      stopClock();
      seekTo(t);
      return state.viewer.state();
    },
    tick(now) {
      stepFrame(Number.isFinite(now) ? now : performance.now());
      return {
        transport: { playing: state.playing, time: state.time },
        sfxPlayed: audio.sfxPlayedCount(),
      };
    },
    setSpeed(value) {
      setSpeed(value);
      return state.speed;
    },
    setPerspective(enabled, tiltDeg, laneCoverPercent, sceneScale) {
      return visualSettingsView.setPerspective(enabled, tiltDeg, laneCoverPercent, sceneScale);
    },
    setAbLoop(a, b) {
      setAbLoop(a, b);
      return { ...state.ab };
    },
    audio: () => audio.snapshot(state.useSongAudio, state.useSfx),
    setSfxSet(name) {
      return audioView.setSfxSet(name);
    },
    events: () =>
      state.viewer
        ? state.viewer.events(0)
        : { total: 0, events: [] },
    timeline: () => state.density,
    transport: () => ({
      playing: state.playing,
      starting: state.starting,
      audioPending: state.audioPending,
      speed: state.speed,
      time: state.time,
      first: state.first,
      end: state.end,
      ab: { ...state.ab },
      runStarted: runState.runStarted,
      audioDriven: runState.audioDriven,
      contaminated: runState.contaminated,
      audioEnded: runState.audioEnded,
    }),
    timingRun: () => runState.snapshot(),
    calibration: () =>
      runState.runStarted && state.viewer
        ? state.viewer.calibration(runState.audioDriven, runState.contaminated)
        : null,
    library: () => ({
      source: catalog.source,
      total: catalog.songs.length,
      shown: libraryView.filteredCount(),
      charts: catalog.chartCount(),
      type4: catalog.type4ChartCount(),
      audio: catalog.audioCount(),
      sfxSets: Object.keys(catalog.sfxManifest?.sets || {}).length,
      root: catalog.data?.fumens_root ?? catalog.data?.charts_root ?? null,
    }),
    songs: () =>
      catalog.songs.map((song) => ({
        id: song.id,
        title: song.title,
        artist: song.artist,
        version: song.version,
        dir: song.dir,
        cover: song.cover,
        audio: song.audio,
        jacket: song.jacket,
        charts: Object.keys(song.charts),
      })),
    song: (id) => catalog.findSong(id) ?? null,
    validateCapture(observationsJson, frameOffset = 0) {
      const report = state.viewer.validateCapture(observationsJson, frameOffset);
      state.eventCursor = null;
      updateHud();
      timelineView.draw();
      return report;
    },
    validateRouteCapture(observationsJson) {
      const report = state.viewer.validateRouteCapture(observationsJson);
      state.eventCursor = null;
      updateHud();
      timelineView.draw();
      return report;
    },
    seekTo,
    play: startClock,
    pause: stopClock,
    options: () => (state.loaded ? state.loaded.options : null),
    status: () => playbackView.status(),
    skin: () => skinView.report(),
    hudFrame: () => state.viewer.hudFrame(state.speed)?.slice(),
    openSettings: (open = true) => layoutView.setSettingsOpen(Boolean(open)),
  };

  await handleUrlParams();
  const collection = $('justCollection');
  collection.addEventListener('change', () => state.viewer.loadCollection(collection.checked));
  state.viewer.loadCollection(collection.checked);
  requestAnimationFrame(frame);
}

async function handleUrlParams() {
  const route = parseViewerUrl(window.location.href);
  optionsView.setValues({
    mode: route.mode,
    side: route.side,
    seed: route.seed,
    opponent: route.opponent,
    hiSpeed: route.hiSpeed,
    gauge: route.gauge,
  });
  if (route.settings) layoutView.setSettingsOpen(true);
  if (route.speed != null) setSpeed(route.speed);
  libraryView.setFilters(
    Object.fromEntries(Object.entries(route.filters).filter(([, value]) => value != null)),
  );
  if (route.filtersChanged) {
    libraryView.render();
  }
  await applyOptions();
  if (route.mods != null || route.modrate != null || legacyFallMod(route.fall)) {
    let nextMods =
      route.mods != null || route.modrate != null
        ? parseModsUrlParam(route.mods, route.modrate)
        : modState;
    const legacyMod = legacyFallMod(route.fall);
    if (legacyMod && !nextMods.enabled.has(legacyMod)) {
      nextMods = toggleMod(nextMods, legacyMod).state;
    }
    applyMods(nextMods);
  }

  try {
    if (route.chart != null) {
      await loadChartFromPath(route.chart);
    } else if (route.song != null) {
      const song = catalog.findSong(route.song);
      if (song) {
        await loadSong(song, resolveDiff(song, route.diff));
      }
    }
  } catch (error) {
    setStatus('error.load_failed', { reason: errorDescriptor(error) }, true, true);
  }
  if (route.time !== null) seekTo(route.time);
  if (route.playing) await startClock();
}

// ---------------------------------------------------------------- canvas / clock

function sizeCanvas() {
  const viewport = $('viewport');
  const canvas = $('canvas');
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = Math.max(1, Math.round(viewport.clientWidth * dpr));
  const h = Math.max(1, Math.round(viewport.clientHeight * dpr));
  if (canvas.width === w && canvas.height === h) return;
  canvas.width = w;
  canvas.height = h;
  if (state.viewer) state.viewer.resize(w, h);
}

function frame(now) {
  requestAnimationFrame(frame);
  cardSelection.draw(now);
  stepFrame(now);
}

/// Advance judgement for a local press without drawing. Pointer events arrive between
/// animation frames; waiting for the next frame otherwise delays the local attack sound by up
/// to one display interval. The next `stepFrame` still owns presentation.
function flushLocalInput(now = performance.now()) {
  if (!state.playing || !state.viewer) return;
  const clock = sampleClock(now);
  if (!(clock.time > state.time)) return;
  state.time = clock.time;
  state.lastNow = clock.lastNow;
  state.viewer.step(state.time, pollJudgements);
  audio.pumpSfxSchedule(state.time, state.speed, state.playing);
}

/// One clock/scene/SFX update. The rAF loop calls this; the debug API can call it manually on
/// headless pages where Chromium throttles animation frames.
function stepFrame(now) {
  if (!state.viewer) return;

  let finished = false;
  if (state.playing) {
    const clock = sampleClock(now);
    state.time = clock.time;
    state.lastNow = clock.lastNow;

    boundaryFields.time = state.time;
    boundaryFields.first = state.first;
    boundaryFields.end = state.end;
    boundaryFields.loop = state.ab;
    const boundary = resolveBoundary(boundaryFields, boundaryResult);
    if (boundary.action === 'loop') {
      seekTo(state.ab.a, true);
    } else {
      state.time = boundary.time;
      if (boundary.action === 'stop') {
        finished = true;
        stopClock();
      }
    }
  }

  // The scene interpolates object motion inside a logic step; rendering only at
  // step crossings would freeze that interpolation two frames out of three on a
  // display faster than 60 Hz. The wasm side no-ops when the time did not move.
  if (replayEvents) {
    while (replayIndex < replayEvents.length && replayEvents[replayIndex].time <= state.time) {
      const item = replayEvents[replayIndex++];
      state.viewer.pointer(item.id, item.kind, item.x * $('canvas').width, item.y * $('canvas').height, item.time);
    }
    if (replayIndex >= replayEvents.length) replayEvents = null;
  }
  if (state.time !== state.lastRenderedTime || state.viewer.needsRender()) {
    state.viewer.advance(state.time, pollJudgements);
    state.lastRenderedTime = state.time;
  }
  gameplayHud.draw(state.viewer, state);
  const milestone = state.viewer.raw.milestone();
  if (state.playing && milestone && milestone !== state.milestone) audio.playCue(milestone === 2 ? 'exc' : 'fc');
  state.milestone = milestone;
  if (state.playing) audio.syncPlaybackRate(state.time, state.speed);
  audio.pumpSfxSchedule(state.time, state.speed, state.playing);
  if (finished) {
    audio.playCue('result_in');
    if (!replaying) state.viewer.finishCollection();
    analysisFinished(replaying ? null : state.viewer.runReport(0), inputOverflow ? [] : recordedInputs);
    recordedInputs = [];
    inputOverflow = false;
    replaying = false;
  }
  const timelineFrame = frameAtTime(state.time);
  if (timelineFrame !== state.lastTimelineTime) {
    timelineView.draw();
    state.lastTimelineTime = timelineFrame;
  }

  state.frames += 1;
  if (now - state.fpsAt >= 500) {
    const fps = (state.frames * 1000) / Math.max(1, now - state.fpsAt);
    state.fps = fps;
    state.frames = 0;
    state.fpsAt = now;
    playbackView.updateFps(fps);
  }
  if (now - state.hudAt >= HUD_INTERVAL_MS) {
    state.hudAt = now;
    updateHud();
  }
  if (now - state.diagnosticsAt >= DIAGNOSTICS_INTERVAL_MS) {
    state.diagnosticsAt = now;
    try {
      state.lastDiagnostics = state.viewer.diagnostics();
      const diagnosticMessage =
        state.lastDiagnostics.device_lost_message ||
        state.lastDiagnostics.last_uncaptured_error ||
        state.lastDiagnostics.last_surface_error ||
        '';
      if (diagnosticMessage && diagnosticMessage !== state.lastReportedDiagnostic) {
        state.lastReportedDiagnostic = diagnosticMessage;
        setStatus('status.render_error', { reason: diagnosticMessage }, true, true);
      }
    } catch {
      state.lastDiagnostics = { error: 'diagnostics unavailable' };
    }
  }
}

function sampleClock(now) {
  clockFields.time = state.time;
  clockFields.lastNow = state.lastNow;
  clockFields.now = now;
  clockFields.speed = state.speed;
  clockFields.tempo = state.tempo;
  clockFields.audioTime = audio.isDrivingClock()
    ? audio.clockTime(state.time, state.speed) : null;
  return advanceClock(clockFields, clockResult);
}

async function startClock() {
  if (!state.loaded || state.audioPending || state.starting) return;
  if (state.time >= state.end - 1e-6) seekTo(state.first);
  state.starting = true;
  const token = ++state.clockToken;
  audio.ensureContext();
  audio.ensureSfxLoaded(state.useSfx, audio.sfxSetName(), catalog.sfxManifest?.sets?.[audio.sfxSetName()]);
  ensureSfxSchedule();
  // The first suspended -> running transition is asynchronous; only start once it resolves (or
  // times out) so wall-clock fallback cannot run ahead of the decoded song audio.
  await audio.ensureRunning();
  if (token !== state.clockToken || !state.loaded || state.audioPending) {
    state.starting = false;
    updateTransport();
    return;
  }
  state.playing = true;
  if (audio.hasBuffer()) {
    audio.startAt(state.time, state.speed);
  }
  const snapshot = {
    offsetMs: audioView.offsetMs(),
    audioId: audio.resource().id,
    driving: audio.isDrivingClock(),
  };
  if (runState.runStarted) runState.resume(snapshot);
  else runState.startNew(snapshot);
  audio.resetSfxSchedule(state.time, true, state.speed);
  // Context creation and schedule setup may block; start the fallback clock after they finish.
  state.lastNow = performance.now();
  updateTransport();
  updateHud();
  state.starting = false;
}

function stopClock() {
  resetPlayfieldInput?.();
  state.clockToken += 1;
  state.starting = false;
  state.playing = false;
  audio.stopSource();
  audio.stopScheduledSfx();
  updateTransport();
}

function synchronizeViewerAt(time) {
  state.eventCursor = null;
  state.lastRenderedTime = null;
  state.lastTimelineTime = null;
  state.eventCursor = state.viewer.advance(time);
  state.lastRenderedTime = time;
}

function seekTo(time, keepPlaying = false) {
  if (!state.loaded) return;
  resetPlayfieldInput?.();
  const target = clamp(Number.isFinite(time) ? time : state.first, state.first, state.end);
  const rewound = frameAtTime(target) < frameAtTime(state.time);
  state.time = target;
  audio.seek(state.time, state.playing, state.speed);
  audio.resetSfxSchedule(state.time, state.playing, state.speed);
  state.lastNow = performance.now();
  synchronizeViewerAt(state.time);
  if (rewound) {
    recordedInputs = [];
    inputOverflow = false;
    if (state.playing) {
      runState.startNew({
        offsetMs: audioView.offsetMs(),
        audioId: audio.resource().id,
        driving: audio.isDrivingClock(),
      });
      timingView.resetRun();
    } else {
      runState.reset();
      timingView.resetRun();
    }
  }
  updateHud();
  timelineView.invalidate();
  timelineView.draw();
  if (keepPlaying && !state.playing) startClock();
}

function seekBy(delta) {
  if (!state.loaded) return;
  seekTo(state.time + delta);
}

function updateTransport() {
  playbackView.updateTransport({
    loaded: Boolean(state.loaded),
    playing: state.playing,
    time: state.time,
    end: state.end,
    density: state.density,
    ab: state.ab,
    canPlay: Boolean(state.loaded) && !state.audioPending,
  });
}

// ---------------------------------------------------------------- chart loading

function invalidatePendingLoads() {
  state.songLoadToken += 1;
  clearAudioPending();
}

async function loadChartText(text, name, identity = name, isCurrent = null) {
  if (!state.viewer) throw new Error('renderer not ready');
  if (!isCurrent) invalidatePendingLoads();
  if (isCurrent && !isCurrent()) return null;
  stopClock();
  recordedInputs = [];
  inputOverflow = false;
  replayEvents = null;
  replayIndex = 0;
  runState.reset();
  timingView.resetRun();
  audio.clear();
  state.eventCursor = null;
  syncOptionsBeforeLoad();
  setStatus('status.parsing_chart');
  await nextFrame();
  if (isCurrent && !isCurrent()) return null;
  let loaded;
  try {
    loaded = state.viewer.setChart(text, name, identity);
    state.viewer.setSpeed(state.speed);
  } catch (error) {
    setStatus('status.chart_load_failed', { reason: errorDescriptor(error) }, true, true);
    throw error;
  }
  try {
    state.chartJson = JSON.parse(text);
  } catch {
    state.chartJson = null;
  }
  applyLoaded(loaded);
  refreshSfxSchedule();
  synchronizeViewerAt(state.time);
  refreshDensity();
  updateTrackLabel();
  // 移动端曲库是全屏覆盖: 谱面一载入就收起它露出画面(桌面并排布局不需要)。
  // 每次新谱面都收——覆盖 decide 播放、双击卡片、拖入文件与深链进入。
  if (mobileQuery.matches) layoutView.setLibraryCollapsed(true);
  setStatus('status.chart_loaded', { name, count: loaded.info.notes }, false);
  return loaded;
}

async function loadChartFromPath(path, meta = null, isCurrent = null) {
  if (!isCurrent) invalidatePendingLoads();
  const text = await catalog.chartText(path);
  if (isCurrent && !isCurrent()) return null;
  const name = path.split('/').pop() || path;
  if (!meta) {
    const found = catalog.findSongByPath(path);
    if (found) {
      meta = {
        id: found.song.id,
        title: found.song.title,
        artist: found.song.artist,
        diff: found.diff,
        level: found.song.charts[found.diff]?.level ?? null,
        path,
      };
      state.selection = { id: found.song.id, diff: found.diff };
      state.browse = { id: found.song.id, diff: found.diff };
      libraryView.syncSelection(found.song.id);
      detailView.render();
    }
  }
  state.trackMeta = meta;
  const loaded = await loadChartText(text, name, path, isCurrent);
  return loaded;
}

async function loadSong(song, diff) {
  if (!song) return null;
  const target = resolveDiff(song, diff);
  if (!target) return null;
  const chart = song.charts[target];
  state.selection = { id: song.id, diff: target };
  state.browse = { id: song.id, diff: target };
  state.trackMeta = {
    id: song.id,
    title: song.title,
    artist: song.artist,
    diff: target,
    level: chart.level ?? null,
    path: chart.path,
  };
  libraryView.syncSelection(song.id);
  detailView.render();
  updateTrackLabel();
  libraryView.reveal(song.id);
  const hasAudio = Boolean(state.useSongAudio && song.audio && song.dir);
  const loadToken = ++state.songLoadToken;
  const pendingToken = hasAudio ? beginAudioPending() : null;
  try {
    const loaded = await loadChartFromPath(
      chart.path,
      state.trackMeta,
      () => loadToken === state.songLoadToken,
    );
    if (loadToken !== state.songLoadToken) return null;
    if (!loaded) return null;
    // Ring count follows the original difficulty split (docs/ui-design.md): BASIC/MEDIUM use
    // the two outer slots, HARD/WHITE HARD all three.
    state.viewer?.setRingXs(target === 'b' || target === 'm' ? [128, 640] : [128, 384, 640]);
    // Claim a fresh slot for the decode: toggling audio during the chart fetch can invalidate
    // the chart-phase owner while this load is still about to decode the song.
    const decodePending = Boolean(state.useSongAudio && song.audio && song.dir)
      ? beginAudioPending()
      : null;
    try {
      await loadSongAudio(song);
    } finally {
      if (decodePending !== null) endAudioPending(decodePending);
    }
    if (loadToken !== state.songLoadToken) return null;
    updateUrl(song.id, target);
    return loaded;
  } catch (error) {
    setStatus('error.load_failed', { reason: errorDescriptor(error) }, true, true);
    return null;
  } finally {
    if (pendingToken !== null) endAudioPending(pendingToken);
  }
}

function clearChart() {
  stopClock();
  runState.reset();
  timingView.resetRun();
  invalidatePendingLoads();
  audio.clear();
  state.viewer?.clearChart();
  state.loaded = null;
  state.hud = null;
  state.eventCursor = null;
  state.trackMeta = null;
  state.time = 0;
  state.first = 0;
  state.end = 1;
  state.density = null;
  updateTrackLabel();
  updateModeUi();
  updateTransport();
  updateHud();
  timelineView.invalidate();
  timelineView.draw();
}

function syncOptionsBeforeLoad() {
  if (!state.viewer) return;
  try {
    const options = optionsView.read();
    state.viewer.setGaugeMode(options.gauge);
    state.viewer.setOptions(options.seed, options.side, options.opponent, options.mode, options.hiSpeed);
  } catch {
    /* an invalid seed keeps the previous viewer options; chart loading reports no error for that */
  }
}

function applyLoaded(loaded, keepTime = false) {
  state.loaded = loaded;
  state.first = loaded.first_time;
  audio.firstTime = state.first;
  state.end = loaded.end_time;
  if (!keepTime) state.time = loaded.time;
  state.time = clamp(state.time, state.first, state.end);
  state.hud = null;

  optionsView.applySnapshot(loaded.options);
  syncModsFromLoadedOptions(loaded.options, { restart: false });

  playbackView.updateInfo(loaded);
  updateModeUi();
  updateTrackLabel();
  updateHud();
  updateTransport();
  timelineView.draw();
}

/// Compute the chart's automatic one-shots once per playback configuration. The Rust side runs a
/// detached AutoPlay simulation and caches the packed schedule; the audio clock can then queue
/// rival / AutoPlay voices before the render loop reaches them.
function ensureSfxSchedule() {
  if (!state.loaded || !state.useSfx || !state.viewer || audio.hasSfxSchedule()) return;
  try {
    const schedule = state.viewer.sfxSchedule();
    if (schedule) audio.setSfxSchedule(schedule, state.loaded.options.mode);
  } catch (error) {
    console.warn('automatic SFX schedule unavailable', error);
  }
}

function refreshSfxSchedule() {
  audio.setSfxSchedule(null);
  ensureSfxSchedule();
}

function updateTrackLabel() {
  playbackView.updateTrackLabel({ trackMeta: state.trackMeta, loaded: state.loaded });
}

// ---------------------------------------------------------------- library

async function initLibrary() {
  const loaded = await catalog.load();
  if (storedImports?.packages?.length > 0) {
    catalog.addImportedPackages(storedImports.packages);
  }
  libraryView.updateCatalogSummary(catalog.snapshot());
  if (loaded.source === 'arcade' || catalog.sfxManifest) {
    audioView.populateSfxSets();
    if (state.useSfx) {
      const set = audio.sfxSetName();
      audio.ensureSfxLoaded(true, set, catalog.sfxManifest?.sets?.[set]);
    }
  }
  libraryView.render();
  libraryReady = true;
}

async function loadLocalChartFile(file) {
  try {
    state.trackMeta = null;
    state.selection = null;
    libraryView.markSelection();
    await loadChartText(await file.text(), file.name);
  } catch {
    /* the status line already shows the error */
  }
}

// ---------------------------------------------------------------- external import

async function handleImportInput({ files, entries }) {
  try {
    const result = entries ? await classifyEntries(entries) : await importFromFiles(files);
    await applyImported(result);
  } catch (error) {
    setStatus('error.import_failed', { reason: errorDescriptor(error) }, true, true);
  }
}

async function applyImported(result) {
  await importStore.save({ packages: result.packages, sfx: result.sfx });
  catalog.addImportedPackages(result.packages);
  if (result.sfx?.size > 0) {
    catalog.setImportedSfx(new Map([...catalog.importedSfx, ...result.sfx]));
    audioView.populateSfxSets();
    audio.clearSfx();
    if (state.useSfx) {
      audio.ensureSfxLoaded(true, audio.sfxSetName(), catalog.sfxManifest?.sets?.[audio.sfxSetName()]);
    }
  }
  if (result.skinPacks.length) await skins.run(() => skins.add(result.skinPacks, undefined, result.embeddedIds));
  libraryView.updateCatalogSummary(catalog.snapshot());
  libraryView.render();
  const counts = {
    packages: result.packages?.length ?? 0,
    skin: result.skinPacks.reduce((sum, pack) => sum + pack.size, 0),
    sfx: result.sfx?.size ?? 0,
  };
  const errors = result.errors ?? [];
  if (errors.length > 0) {
    setStatus('status.imported_errors', {
      ...counts,
      errors: errors.length,
      reason: errors[0],
    }, true, true);
  } else if (counts.packages + counts.skin + counts.sfx > 0) {
    setStatus('status.imported', counts, false);
  } else {
    setStatus('status.import_none', {}, true);
  }
}

async function clearImportedResources() {
  await importStore.clear();
  catalog.removeImportedPackages();
  catalog.clearImportedSfx();
  audioView.populateSfxSets();
  audio.clearSfx();
  await skins.restore(null);
  libraryView.updateCatalogSummary(catalog.snapshot());
  libraryView.render();
  setStatus('status.import_cleared');
}

// ---------------------------------------------------------------- detail panel

/// Select a song in the music-select sense: the card highlights, the detail panel shows it and
/// the decision button arms. Nothing loads until the decide button or Enter; tapping the same
/// card again cycles its difficulty instead, mirroring the arcade flow.
function selectBrowse(song) {
  if (!song) return;
  const diff = cycleBrowseDiff(song, state.browse, state.selection);
  if (diff == null) return;
  state.browse = { id: song.id, diff };
  libraryView.syncSelection(song.id);
  cardSelection.touch(libraryView.rowFor(song.id));
  detailView.render();
  libraryView.reveal(song.id);
}

function decidePlay() {
  const song = state.browse ? catalog.findSong(state.browse.id) : null;
  if (!song) return;
  loadSong(song, state.browse.diff).then((loaded) => {
    if (loaded) {
      audio.playCue('decide');
      startClock();
    }
  });
}

// ---------------------------------------------------------------- options

async function applyOptions() {
  updateModeUi();
  if (!state.viewer) return { loaded: false };
  let options;
  try {
    options = optionsView.read();
  } catch (error) {
    if (error?.i18nKey) setStatus(error.i18nKey, error.i18nParams ?? {}, true);
    else setStatus('error.settings_apply_failed', { reason: errorDescriptor(error) }, true);
    return state.viewer.loaded();
  }
  const time = state.loaded ? state.time : 0;
  const wasPlaying = state.playing;
  if (wasPlaying) stopClock();
  try {
    recordedInputs = [];
    inputOverflow = false;
    replayEvents = null;
    state.viewer.setGaugeMode(options.gauge);
    const loaded = state.viewer.setOptions(
      options.seed,
      options.side,
      options.opponent,
      options.mode,
      options.hiSpeed,
    );
    state.viewer.setSpeed(state.speed);
    syncModsFromLoadedOptions(loaded.options, { restart: false });
    if (state.loaded) {
      runState.reset();
      timingView.resetRun();
      applyLoaded(loaded, true);
      refreshSfxSchedule();
      state.time = clamp(time, state.first, state.end);
      synchronizeViewerAt(state.time);
      updateHud();
      timelineView.draw();
      if (wasPlaying) startClock();
    }
    return loaded;
  } catch (error) {
    setStatus('error.settings_apply_failed', { reason: errorDescriptor(error) }, true, true);
    return state.viewer.loaded();
  }
}

function currentTempo() {
  return TempoMap.fromModState(modState, state.loaded?.rampDuration ?? state.loaded?.duration ?? 0);
}

function syncAudioMods({ restart = false } = {}) {
  audio.setSongMuted(modState.enabled.has('muted'));
  const tempo = currentTempo();
  state.tempo = tempo;
  const snapshot = toModsSnapshot(modState);
  audio.setTempo(tempo, snapshot.rate?.pitch !== 'follow_rate');
  if (state.loaded && state.viewer && modState.enabled.has('nightcore')) {
    try {
      audio.setNightcoreSchedule(state.viewer.nightcoreSchedule());
    } catch {
      audio.setNightcoreSchedule(null);
    }
  } else {
    audio.setNightcoreSchedule(null);
  }
  if (restart) {
    if (state.playing && audio.hasBuffer()) audio.startAt(state.time, state.speed);
    audio.resetSfxSchedule(state.time, state.playing, state.speed);
  }
}

function syncModsFromLoadedOptions(options, { restart = false } = {}) {
  if (!options?.mods) return;
  modState = fromModsSnapshot(options.mods, modState);
  modsView.setState(modState);
  syncAudioMods({ restart });
}

function applyMods(nextState) {
  modState = nextState;
  modsView.setState(modState);
  if (!state.viewer) {
    syncAudioMods({ restart: false });
    updateHud();
    return null;
  }
  const time = state.loaded ? state.time : 0;
  const wasPlaying = state.playing;
  let loaded;
  try {
    loaded = state.viewer.setMods(toModsSnapshot(modState));
  } catch (error) {
    setStatus('error.settings_apply_failed', { reason: errorDescriptor(error) }, true, true);
    return state.viewer.loaded();
  }
  if (loaded?.options) {
    if (loaded.options.mode) optionsView.setValues({ mode: loaded.options.mode });
    if (loaded.options.mods) {
      modState = fromModsSnapshot(loaded.options.mods, modState);
      modsView.setState(modState);
    }
  }
  syncAudioMods({ restart: false });
  if (state.loaded) {
    recordedInputs = [];
    inputOverflow = false;
    replayEvents = null;
    runState.reset();
    timingView.resetRun();
    applyLoaded(loaded, true);
    refreshSfxSchedule();
    state.time = clamp(time, state.first, state.end);
    synchronizeViewerAt(state.time);
    updateHud();
    timelineView.draw();
    if (wasPlaying) {
      if (audio.hasBuffer()) audio.startAt(state.time, state.speed);
      audio.resetSfxSchedule(state.time, true, state.speed);
      state.lastNow = performance.now();
    } else {
      audio.resetSfxSchedule(state.time, false, state.speed);
    }
  } else {
    updateModeUi();
    updateHud();
  }
  return loaded;
}

function updateModeUi() {
  $('canvas').classList.toggle('game-input', optionsView.mode() === 'game');
  playbackView.updateMode({ mode: optionsView.mode(), loaded: Boolean(state.loaded) });
}

// ---------------------------------------------------------------- HUD / timeline

function updateHud() {
  const canPlay = Boolean(state.loaded) && !state.audioPending;
  if (!state.viewer || !state.loaded) {
    playbackView.updateHud({
      hud: null,
      loaded: state.loaded,
      playing: state.playing,
      time: state.time,
      end: state.end,
      density: state.density,
      ab: state.ab,
      canPlay: false,
    });
    timingView.updateHud({
      hud: null,
      loaded: false,
      playing: state.playing,
      timing: null,
    });
    runState.observeSamples(0);
    modsView.updateHud(null);
    return;
  }
  let hud;
  try {
    hud = state.viewer.hud();
  } catch {
    timingView.updateHud({ hud: null, loaded: false, playing: state.playing, timing: null });
    return;
  }
  state.hud = hud;
  const timing = hud?.timing ?? null;
  const samples = Number(timing?.samples ?? 0);
  if (state.playing) {
    runState.noteAudioEvent(
      { type: 'clock', resource: audio.resource(), driving: audio.isDrivingClock() },
      { playing: state.playing, stateTime: state.time, samples },
    );
  }
  runState.observeSamples(samples);
  timingView.updateHud({
    hud,
    loaded: state.loaded,
    playing: state.playing,
    timing,
  });
  playbackView.updateHud({
    hud,
    loaded: state.loaded,
    playing: state.playing,
    time: state.time,
    end: state.end,
    density: state.density,
    ab: state.ab,
    canPlay,
  });
  modsView.updateHud(hud);
}

function refreshDensity() {
  if (!state.loaded) {
    state.density = null;
    updateTransport();
    timelineView.invalidate();
    timelineView.draw();
    return;
  }
  let data = null;
  try {
    data = state.viewer.timeline(480);
  } catch (error) {
    console.warn('timeline read failed:', error);
  }
  if (!data && state.chartJson?.notes) {
    data = densityFromChart(state.chartJson, state.first, state.end, 480);
  }
  if (!data || !Array.isArray(data.counts)) {
    state.density = null;
  } else {
    const total = data.counts.reduce((sum, count) => sum + count, 0);
    state.density = {
      ...data,
      name: state.loaded.name,
      total,
      max: Math.max(1, ...data.counts),
    };
  }
  updateTransport();
  timelineView.invalidate();
  timelineView.draw();
}

// ---------------------------------------------------------------- A-B loop

function cycleAb() {
  if (!state.loaded) return;
  const transition = cycleLoop(state.ab, state.time);
  state.ab = transition.loop;
  if (transition.action === 'set-a') {
    setStatus('ab.set_a', { time: formatClock(state.time) });
  } else if (transition.action === 'update-a') {
    setStatus('ab.update_a', { time: formatClock(state.time) });
  } else if (transition.action === 'set-b') {
    setStatus('ab.set', { a: formatClock(state.ab.a), b: formatClock(state.ab.b) });
  } else {
    setStatus('ab.cancelled');
  }
  updateTransport();
  timelineView.invalidate();
  timelineView.draw();
}

function setAbLoop(a, b) {
  state.ab = normalizeLoop(a, b, state.first, state.end);
  updateTransport();
  timelineView.invalidate();
  timelineView.draw();
}

// ---------------------------------------------------------------- audio

function beginAudioPending() {
  const token = ++state.audioLoadToken;
  state.audioPendingOwners.add(token);
  state.audioPending = true;
  updateTransport();
  return token;
}

function endAudioPending(token) {
  if (token == null || !state.audioPendingOwners.delete(token)) return;
  state.audioPending = state.audioPendingOwners.size > 0;
  updateTransport();
}

function clearAudioPending() {
  state.audioLoadToken += 1;
  state.audioPendingOwners.clear();
  state.audioPending = false;
  updateTransport();
}

async function loadAudioFile(file) {
  const pending = !state.playing;
  const token = pending ? beginAudioPending() : null;
  try {
    return await audio.loadFile(file, {
      getPlayback: () => state,
      onReadError: (error) =>
        setStatus('error.temp_audio_read_failed', { reason: errorDescriptor(error) }, true),
      onDecodeError: (label, error) =>
        setStatus('error.audio_decode_fallback', { label, reason: errorDescriptor(error) }, true),
    });
  } finally {
    if (token !== null) endAudioPending(token);
  }
}

function loadSongAudio(song) {
  if (!state.useSongAudio || !song?.audio || !song.dir) return null;
  return audio.loadSong(song, {
    getPlayback: () => state,
    onReadError: (error) => {
      setStatus('error.song_audio_load_failed', { title: song.title }, true);
      console.warn('song audio:', error);
    },
    onDecodeError: (label, error) => {
      setStatus('error.audio_decode_fallback', { label, reason: errorDescriptor(error) }, true);
    },
  });
}

function setSpeed(value) {
  const speed = Number(value);
  if (!Number.isFinite(speed) || speed <= 0) return;
  playbackControlsView.syncSpeed(speed);
  if (state.playing && audio.isPlaying()) {
    const now = audio.clockTime(state.time, state.speed);
    state.speed = speed;
    state.time = clamp(now, state.first, state.end);
    // startAt replaces the old source atomically (state committed before its restart event), so
    // no transient empty-source HUD sample can look like audio dropped out.
    audio.startAt(state.time, state.speed);
  } else {
    state.speed = speed;
  }
  audio.resetSfxSchedule(state.time, state.playing, state.speed);
  if (state.viewer) state.viewer.setSpeed(speed);
  state.lastNow = performance.now();
}

function pollJudgements(total) {
  if (!state.loaded || !state.viewer) return;
  if (audio.automaticSfxOnly()) {
    state.eventCursor = total;
    return;
  }
  if (state.eventCursor == null || total <= state.eventCursor || !state.useSfx || !audio.sfxCount()) {
    state.eventCursor = total;
    return;
  }
  let data;
  try {
    const packed = state.viewer.eventsPacked(state.eventCursor);
    if (packed) {
      state.eventCursor = audio.playEvents(packed, state.useSfx);
      return;
    }
    data = state.viewer.events(state.eventCursor);
  } catch {
    return;
  }
  for (const row of data.events) audio.playEvent(row, state.useSfx);
  state.eventCursor = data.total;
}

// ---------------------------------------------------------------- UI wiring

function bindUi() {
  resetPlayfieldInput = bindPlayfieldInput($('canvas'), state.viewer, stamp => {
    if (!state.playing || state.loaded?.options.mode !== 'game') return null;
    const now = performance.now();
    return sampleClock(now).time - Math.max(0, now - stamp) * state.speed / 1000;
  }, () => flushLocalInput(), input => {
    if (!replaying && state.loaded?.options.mode === 'game') {
      if (recordedInputs.length < 100000) recordedInputs.push(input);
      else inputOverflow = true;
    }
  });
  libraryView.bind();
  audioView.bind();
  timingView.bind();
  optionsView.bind();
  modsView.bind();
  layoutView.bind();
  fileInputView.bind();
  $('clearImports')?.addEventListener('click', () => skins.run(clearImportedResources).catch(skinError));
  $('skinPreset').addEventListener('change', event => {
    const preset = event.target.value;
    skins.run(() => skins.apply(skins.packs, preset)).catch(skinError);
  });
  playbackControlsView.bind();
  visualSettingsView.bind();

  window.addEventListener('keydown', (event) => {
    const action = keyboardShortcut(event, {
      settingsOpen: layoutView.isSettingsOpen(),
      hasBrowse: Boolean(state.browse),
    });
    if (!action) return;
    if (action.preventDefault) event.preventDefault();
    switch (action.type) {
      case 'close-settings':
        layoutView.setSettingsOpen(false);
        break;
      case 'toggle-play':
        if (state.playing) stopClock();
        else startClock();
        break;
      case 'seek':
        seekBy(action.delta);
        break;
      case 'seek-home':
        seekTo(state.first);
        break;
      case 'decide':
        decidePlay();
        break;
      case 'cycle-loop':
        if (state.loaded) cycleAb();
        break;
      case 'toggle-settings':
        layoutView.setSettingsOpen(!layoutView.isSettingsOpen());
        break;
      case 'toggle-library':
        layoutView.toggleLibrary();
        break;
      case 'toggle-opponent':
        optionsView.toggleOpponent();
        applyOptions();
        break;
      case 'cycle-hi-speed': {
        optionsView.cycleHiSpeed(action.direction);
        applyOptions();
        break;
      }
      case 'select-difficulty': {
        const song = state.browse ? catalog.findSong(state.browse.id) : null;
        if (song?.charts?.[action.diff]) {
          state.browse = { id: song.id, diff: action.diff };
          libraryView.syncSelection(song.id);
          detailView.render();
        }
        break;
      }
      default:
        break;
    }
  });

  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) state.lastNow = performance.now();
  });

}

async function runToEnd() {
  if (!state.loaded || state.loaded.options.mode === 'preview') return;
  stopClock();
  setStatus('status.verifying_full');
  await nextFrame();
  try {
    const result = state.viewer.runToEnd();
    state.time = result.time;
    state.eventCursor = null;
    state.lastNow = performance.now();
    updateHud();
    timelineView.draw();
    setStatus('status.verify_complete', {
      hash: result.hash,
      frame: result.frame,
      events: result.events,
    });
  } catch (error) {
    setStatus('status.verify_failed', { reason: errorDescriptor(error) }, true, true);
  }
}

// ---------------------------------------------------------------- helpers

function updateUrl(songId, diff) {
  try {
    window.history.replaceState(null, '', songUrl(window.location.href, songId, diff));
  } catch {
    /* file:// or a sandboxed document */
  }
}

function nextFrame() {
  return new Promise((resolve) => requestAnimationFrame(() => resolve()));
}

function showBootError(error) {
  const box = $('boot-error');
  box.classList.remove('hidden');
  const reason = error?.stack || error?.message || String(error);
  box.textContent = t('boot.failed', { reason }) + '\n\n' + t('boot.webgl_hint');
  console.error(error);
}
