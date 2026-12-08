// ReflecBeat Viewer front end.
//
// The Rust/wasm side owns chart parsing, the runtime table, the 60 Hz stepping, the judgement and
// the wgpu draw. This file coordinates the platform clock, playback workflow and page-level DOM:
//
//   performance.now() or audio.currentTime  ->  viewer.advance(time)
//
// The viewer never counts render frames. Changing the display refresh rate changes how often the
// same time is sampled, not which logic step is reached.

import init, { builtin_card_touch, create_viewer } from './pkg/rbviewer.js';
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
import { normalizeGauge, normalizeMode } from './options.mjs';
import { OptionsView } from './options-view.mjs';
import { LayoutView } from './layout-view.mjs';
import { FileInputView } from './file-input-view.mjs';
import { PlaybackView, errorText, formatClock } from './playback-view.mjs';
import { CardSelection } from './card-selection.mjs';
import { CardColumns } from './card-columns.mjs';
import { SkinView } from './skin-view.mjs';
import { PlaybackControlsView } from './playback-controls-view.mjs';
import { VisualSettingsView } from './visual-settings-view.mjs';

const $ = (id) => document.getElementById(id);
// 与 style.css 的移动端断点一致: 该宽度以下曲库是全屏覆盖抽屉,载入谱面后自动收起
const mobileQuery = window.matchMedia('(max-width: 900px)');
const catalog = new LibraryCatalog();
const audio = new AudioEngine(catalog);
const skinCatalog = new SkinCatalog();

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
  seeking: false,
  time: 0,
  first: 0,
  end: 1,
  speed: 1,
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
    volume: $('volume'),
    volumeValue: $('volumeValue'),
    audioHint: $('audioHint'),
  },
  getPlayback: () => ({ time: state.time, speed: state.speed, playing: state.playing }),
  onSongAudioChange: (enabled) => {
    state.useSongAudio = enabled;
    if (!enabled && audio.kindName() === 'song') audio.clear();
    if (enabled) {
      const song = state.selection ? catalog.findSong(state.selection.id) : null;
      if (song) loadSongAudio(song);
    }
  },
  onSfxChange: (enabled) => {
    state.useSfx = enabled;
    if (enabled) {
      const set = audio.sfxSetName();
      audio.ensureSfxLoaded(enabled, set, catalog.sfxManifest?.sets?.[set]);
    }
  },
  onAudioFile: loadAudioFile,
  onStatus: setStatus,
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
  onSkinChange: (enabled) => {
    skinView.select(enabled);
    const loaded = state.viewer?.loaded();
    if (loaded?.loaded && loaded.first_time !== state.first) {
      // The selected READY movie can change the negative transport span. A seek
      // is only needed if the old playhead moved (at the start or outside it).
      const moved = loaded.time !== state.time;
      applyLoaded(loaded);
      if (moved) seekTo(loaded.time);
    } else {
      timelineView.draw();
    }
  },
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
    dragOverlay: $('dragOverlay'),
  },
  onChartFile: loadLocalChartFile,
  onAudioFile: loadAudioFile,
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
    version: $('versionFilter'),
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
const timelineView = new TimelineView({
  canvas: $('timeline'),
  wrap: $('timelineWrap'),
  tip: $('timelineTip'),
  getSnapshot: () => ({
    loaded: Boolean(state.loaded),
    density: state.density,
    first: state.first,
    end: state.end,
    time: state.time,
    ab: state.ab,
    hoverTime: state.hoverTime,
    timelineDragging: playbackControlsView?.isDragging() ?? false,
  }),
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
    hitStyleLower: $('hitStyleLower'),
    hitStyleUpper: $('hitStyleUpper'),
  },
  getViewer: () => state.viewer,
});

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
let resetPlayfieldInput;

function setStatus(...args) {
  return playbackView.setStatus(...args);
}

main().catch(showBootError);

async function main() {
  sizeCanvas();
  try {
    await init();
  } catch (error) {
    showBootError(new Error('wasm 初始化失败：' + errorText(error)));
    return;
  }

  let rawViewer;
  try {
    rawViewer = await create_viewer($('canvas'));
  } catch (error) {
    showBootError(error);
    return;
  }
  const viewer = new ViewerBridge(rawViewer);
  state.viewer = viewer;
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
  await skinView.load();
  // One-time setup: with an arcade export the checkbox starts checked and toggles between
  // the two atlases; without it there is nothing to switch, so it stays disabled. This must
  // not run on later uploads — the checkbox state is user intent, not a mirror of whatever
  // atlas was uploaded most recently.
  optionsView.reflectSkinAvailability(skinView.hasArcade());
  cardSelection.select(skinView.hasArcade());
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
    async loadChartPath(path) {
      return loadChartFromPath(path);
    },
    async loadSong(id, diff) {
      const song = catalog.findSong(id);
      if (!song) throw new Error(`unknown song ${id}`);
      return loadSong(song, diff);
    },
    async setOptions(seedHex, side, opponent, mode, hiSpeed, gauge) {
      const values = { seed: seedHex, side, opponent, mode: normalizeMode(mode) };
      if (hiSpeed != null) {
        const hs = Number(hiSpeed);
        if (Number.isFinite(hs) && hs >= 1 && hs <= 3) values.hiSpeed = hs;
      }
      if (gauge != null) values.gauge = normalizeGauge(gauge);
      optionsView.setValues(values);
      return applyOptions();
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
      speed: state.speed,
      time: state.time,
      first: state.first,
      end: state.end,
      ab: { ...state.ab },
    }),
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
    setStatus('载入失败：' + errorText(error), true, true);
  }
  if (route.time !== null) seekTo(route.time);
  if (route.playing) startClock();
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

/// One clock/scene/SFX update. The rAF loop calls this; the debug API can call it manually on
/// headless pages where Chromium throttles animation frames.
function stepFrame(now) {
  if (!state.viewer) return;

  let finished = false;
  if (state.playing) {
    const clock = sampleClock(now);
    state.time = clock.time;
    state.lastNow = clock.lastNow;

    if (audio.isPending() && audio.hasBuffer() && state.time >= 0) {
      audio.startAt(state.time, state.speed);
    }

    const boundary = resolveBoundary({
      time: state.time,
      first: state.first,
      end: state.end,
      loop: state.ab,
    });
    state.time = boundary.time;
    if (boundary.action === 'loop') {
      seekTo(state.ab.a, true);
    } else if (boundary.action === 'stop') {
      finished = true;
      stopClock();
    }
  }

  const renderRetry = state.viewer.needsRender();
  // The scene interpolates object motion inside a logic step; rendering only at
  // step crossings would freeze that interpolation two frames out of three on a
  // display faster than 60 Hz. The wasm side no-ops when the time did not move.
  if (state.time !== state.lastRenderedTime || renderRetry) {
    state.viewer.advance(state.time);
    pollJudgements();
    state.lastRenderedTime = state.time;
  }
  if (finished) state.viewer.finishCollection();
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
  if (now - state.hudAt >= 100) {
    state.hudAt = now;
    updateHud();
    try {
      state.lastDiagnostics = state.viewer.diagnostics();
      const diagnosticMessage =
        state.lastDiagnostics.device_lost_message ||
        state.lastDiagnostics.last_uncaptured_error ||
        state.lastDiagnostics.last_surface_error ||
        '';
      if (diagnosticMessage && diagnosticMessage !== state.lastReportedDiagnostic) {
        state.lastReportedDiagnostic = diagnosticMessage;
        setStatus(`渲染异常：${diagnosticMessage}`, true, true);
      }
    } catch {
      state.lastDiagnostics = { error: 'diagnostics unavailable' };
    }
  }
}

function sampleClock(now) {
  const audioTime = audio.hasBuffer() && audio.isPlaying() && state.time >= 0
    ? audio.clockTime(state.time, state.speed) : null;
  return advanceClock({ time: state.time, lastNow: state.lastNow, now, speed: state.speed, audioTime });
}

function startClock() {
  if (!state.loaded) return;
  if (state.time >= state.end - 1e-6) seekTo(state.first, true);
  state.playing = true;
  state.lastNow = performance.now();
  audio.ensureContext();
  audio.ensureSfxLoaded(state.useSfx, audio.sfxSetName(), catalog.sfxManifest?.sets?.[audio.sfxSetName()]);
  if (audio.hasBuffer()) {
    audio.startAt(state.time, state.speed);
  }
  updateTransport();
}

function stopClock() {
  resetPlayfieldInput?.();
  state.playing = false;
  audio.stopSource();
  updateTransport();
}

function synchronizeViewerAt(time) {
  state.eventCursor = null;
  state.lastRenderedTime = null;
  state.lastTimelineTime = null;
  state.viewer.advance(time);
  state.eventCursor = state.viewer.events(0).total;
  state.lastRenderedTime = time;
}

function seekTo(time, keepPlaying = false) {
  if (!state.loaded) return;
  resetPlayfieldInput?.();
  state.time = clamp(Number.isFinite(time) ? time : state.first, state.first, state.end);
  audio.seek(state.time, state.playing, state.speed);
  state.lastNow = performance.now();
  synchronizeViewerAt(state.time);
  updateHud();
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
  });
}

// ---------------------------------------------------------------- chart loading

async function loadChartText(text, name, identity = name) {
  if (!state.viewer) throw new Error('renderer not ready');
  stopClock();
  if (audio.kindName() === 'song') audio.clear();
  state.eventCursor = null;
  syncOptionsBeforeLoad();
  setStatus('解析谱面…');
  await nextFrame();
  let loaded;
  try {
    loaded = state.viewer.setChart(text, name, identity);
    state.viewer.setSpeed(state.speed);
  } catch (error) {
    setStatus('谱面载入失败：' + errorText(error), true, true);
    throw error;
  }
  try {
    state.chartJson = JSON.parse(text);
  } catch {
    state.chartJson = null;
  }
  applyLoaded(loaded);
  synchronizeViewerAt(state.time);
  refreshDensity();
  updateTrackLabel();
  // 移动端曲库是全屏覆盖: 谱面一载入就收起它露出画面(桌面并排布局不需要)。
  // 每次新谱面都收——覆盖 decide 播放、双击卡片、拖入文件与深链进入。
  if (mobileQuery.matches) layoutView.setLibraryCollapsed(true);
  setStatus(`已载入 ${name} · ${loaded.info.notes} 个对象`, false);
  return loaded;
}

async function loadChartFromPath(path, meta = null) {
  const text = await catalog.chartText(path);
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
  const loaded = await loadChartText(text, name, path);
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
  try {
    const loaded = await loadChartFromPath(chart.path, state.trackMeta);
    // Ring count follows the original difficulty split (docs/ui-design.md): BASIC/MEDIUM use
    // the two outer slots, HARD/WHITE HARD all three.
    state.viewer?.setRingXs(target === 'b' || target === 'm' ? [128, 640] : [128, 384, 640]);
    loadSongAudio(song);
    updateUrl(song.id, target);
    return loaded;
  } catch (error) {
    setStatus('载入失败：' + errorText(error), true, true);
    return null;
  }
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
  state.end = loaded.end_time;
  if (!keepTime) state.time = loaded.time;
  state.time = clamp(state.time, state.first, state.end);
  state.hud = null;

  optionsView.applySnapshot(loaded.options);

  playbackView.updateInfo(loaded);
  updateModeUi();
  updateTrackLabel();
  updateHud();
  updateTransport();
  timelineView.draw();
}

function updateTrackLabel() {
  playbackView.updateTrackLabel({ trackMeta: state.trackMeta, loaded: state.loaded });
}

// ---------------------------------------------------------------- library

async function initLibrary() {
  const loaded = await catalog.load();
  libraryView.updateCatalogSummary(loaded);
  if (loaded.source === 'arcade') {
    audioView.populateSfxSets();
  }
  libraryView.render();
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
    if (loaded) startClock();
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
    setStatus(errorText(error), true);
    return state.viewer.loaded();
  }
  const time = state.loaded ? state.time : 0;
  const wasPlaying = state.playing;
  if (wasPlaying) stopClock();
  try {
    state.viewer.setGaugeMode(options.gauge);
    const loaded = state.viewer.setOptions(
      options.seed,
      options.side,
      options.opponent,
      options.mode,
      options.hiSpeed,
    );
    state.viewer.setSpeed(state.speed);
    if (state.loaded) {
      applyLoaded(loaded, true);
      state.time = clamp(time, state.first, state.end);
      synchronizeViewerAt(state.time);
      updateHud();
      timelineView.draw();
      if (wasPlaying) startClock();
    }
    return loaded;
  } catch (error) {
    setStatus('选项应用失败：' + errorText(error), true, true);
    return state.viewer.loaded();
  }
}

function updateModeUi() {
  $('canvas').classList.toggle('game-input', optionsView.mode() === 'game');
  playbackView.updateMode({ mode: optionsView.mode(), loaded: Boolean(state.loaded) });
}

// ---------------------------------------------------------------- HUD / timeline

function updateHud() {
  if (!state.viewer || !state.loaded) {
    playbackView.updateHud({
      hud: null,
      loaded: state.loaded,
      playing: state.playing,
      time: state.time,
      end: state.end,
      density: state.density,
      ab: state.ab,
    });
    return;
  }
  let hud;
  try {
    hud = state.viewer.state();
  } catch {
    return;
  }
  state.hud = hud;
  playbackView.updateHud({
    hud,
    loaded: state.loaded,
    playing: state.playing,
    time: state.time,
    end: state.end,
    density: state.density,
    ab: state.ab,
  });
}

function refreshDensity() {
  if (!state.loaded) {
    state.density = null;
    updateTransport();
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
  timelineView.draw();
}

// ---------------------------------------------------------------- A-B loop

function cycleAb() {
  if (!state.loaded) return;
  const transition = cycleLoop(state.ab, state.time);
  state.ab = transition.loop;
  if (transition.action === 'set-a') {
    setStatus(`A = ${formatClock(state.time)}；再点一次设置 B`);
  } else if (transition.action === 'update-a') {
    setStatus(`A 已更新为 ${formatClock(state.time)}；再点一次设置 B`);
  } else if (transition.action === 'set-b') {
    setStatus(`A–B 循环：${formatClock(state.ab.a)} – ${formatClock(state.ab.b)}`);
  } else {
    setStatus('已清除 A–B 循环');
  }
  updateTransport();
  timelineView.draw();
}

function setAbLoop(a, b) {
  state.ab = normalizeLoop(a, b, state.first, state.end);
  updateTransport();
  timelineView.draw();
}

// ---------------------------------------------------------------- audio

function loadAudioFile(file) {
  return audio.loadFile(file, {
    time: state.time,
    speed: state.speed,
    playing: state.playing,
    onReadError: (error) => setStatus('临时音频读取失败：' + errorText(error), true),
    onDecodeError: (label, error) =>
      setStatus(`${label} 音频解码失败，使用墙钟：${errorText(error)}`, true),
  });
}

function loadSongAudio(song) {
  if (!state.useSongAudio || !song?.audio || !song.dir) return null;
  return audio.loadSong(song, {
    time: state.time,
    speed: state.speed,
    playing: state.playing,
    onReadError: (error) => {
      setStatus(`${song.title} 曲目音频加载失败，使用墙钟`, true);
      console.warn('song audio:', error);
    },
    onDecodeError: (label, error) => {
      setStatus(`${label} 音频解码失败，使用墙钟：${errorText(error)}`, true);
    },
  });
}

function setSpeed(value) {
  const speed = Number(value);
  if (!Number.isFinite(speed) || speed <= 0) return;
  playbackControlsView.syncSpeed(speed);
  if (state.playing && audio.isPlaying()) {
    const now = audio.clockTime(state.time, state.speed);
    audio.stopSource();
    state.speed = speed;
    state.time = clamp(now, state.first, state.end);
    audio.startAt(state.time, state.speed);
  } else {
    state.speed = speed;
  }
  if (state.viewer) state.viewer.setSpeed(speed);
  state.lastNow = performance.now();
}

function pollJudgements() {
  if (!state.loaded || !state.viewer) return;
  let data;
  try {
    data = state.viewer.events(state.eventCursor ?? 0);
  } catch {
    return;
  }
  if (state.eventCursor == null) {
    state.eventCursor = data.total;
    return;
  }
  if (data.total < state.eventCursor) {
    state.eventCursor = data.total;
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
  });
  libraryView.bind();
  audioView.bind();
  optionsView.bind();
  layoutView.bind();
  fileInputView.bind();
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
  setStatus('运行到结尾…');
  await nextFrame();
  try {
    const result = state.viewer.runToEnd();
    state.time = result.time;
    state.eventCursor = null;
    state.lastNow = performance.now();
    updateHud();
    timelineView.draw();
    setStatus(`hash ${result.hash} · frame ${result.frame} · events ${result.events}`);
  } catch (error) {
    setStatus('运行失败：' + errorText(error), true, true);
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
  box.textContent =
    '启动失败：' +
    (error?.stack || error?.message || String(error)) +
    '\n\n请确认浏览器支持 WebGL2，并先运行 scripts/build.sh 生成 www/pkg/。';
  console.error(error);
}
