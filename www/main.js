// ReflecBeat Viewer front end.
//
// The Rust/wasm side owns chart parsing, the runtime table, the 60 Hz stepping, the judgement and
// the wgpu draw. This file owns only the platform clock, the song library and the DOM:
//
//   performance.now() or audio.currentTime  ->  viewer.advance(time)
//
// The viewer never counts render frames. Changing the display refresh rate changes how often the
// same time is sampled, not which logic step is reached.

import init, { create_viewer } from './pkg/rbviewer.js';

const $ = (id) => document.getElementById(id);
const DIFFS = ['b', 'm', 'h', 's', 'w'];
const DIFF_NAMES = {
  b: 'BASIC',
  m: 'MEDIUM',
  h: 'HARD',
  s: 'SPECIAL',
  w: 'WHITE HARD',
};
const MODES = ['game', 'auto', 'preview'];
const collator = new Intl.Collator('ja', { numeric: true, sensitivity: 'base' });

const state = {
  viewer: null,
  loaded: null,
  hud: null,
  chartJson: null,
  library: null,
  librarySource: '',
  songs: [],
  selection: null,
  trackMeta: null,
  density: null,
  playing: false,
  seeking: false,
  wasPlaying: false,
  time: 0,
  first: 0,
  end: 1,
  speed: 1,
  lastNow: 0,
  fps: 0,
  fpsAt: 0,
  frames: 0,
  hudAt: 0,
  audioBuffer: null,
  audioSource: null,
  audioSrc: null,
  audioKind: null,
  audioOk: false,
  audioPending: false,
  audioToken: 0,
  audioStartCtx: 0,
  audioStartOffset: 0,
  audioOffset: 0,
  useSongAudio: true,
  useSfx: true,
  sfxSet: 'default1',
  sfxManifest: null,
  sfxBuffers: new Map(),
  sfxToken: 0,
  sfxLoading: null,
  audioCtx: null,
  eventCursor: null,
  sfxPlayed: 0,
  lastStatus: '',
  skin: null,
  ab: { a: null, b: null },
  filters: { query: '', version: '', diff: '', sort: 'title' },
  timelineDragging: false,
  hoverTime: null,
  settingsOpen: false,
  libraryCollapsed: false,
};

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

main().catch(showBootError);

async function main() {
  sizeCanvas();
  try {
    await init();
  } catch (error) {
    showBootError(new Error('wasm 初始化失败：' + errorText(error)));
    return;
  }

  let viewer;
  try {
    viewer = await create_viewer($('canvas'));
  } catch (error) {
    showBootError(error);
    return;
  }
  state.viewer = viewer;
  $('backend').textContent = viewer.backend();
  $('backend').title = viewer.backend();

  new ResizeObserver(sizeCanvas).observe($('viewport'));
  new ResizeObserver(sizeTimeline).observe($('timelineWrap'));
  sizeCanvas();
  sizeTimeline();
  bindUi();
  updateModeUi();
  await loadSkin();
  await initLibrary();
  await applyOptions();

  window.__rbViewer = {
    get ready() {
      return state.viewer !== null;
    },
    backend: () => state.viewer.backend(),
    state: () => JSON.parse(state.viewer.state_json()),
    loaded: () => JSON.parse(state.viewer.loaded_json()),
    debug: () => JSON.parse(state.viewer.debug_json()),
    runToEnd: () => JSON.parse(state.viewer.run_to_end()),
    async loadChartText(text, name) {
      return loadChartText(text, name);
    },
    async loadChartPath(path) {
      return loadChartFromPath(path);
    },
    async loadSong(id, diff) {
      const song = findSong(id);
      if (!song) throw new Error(`unknown song ${id}`);
      return loadSong(song, diff);
    },
    async setOptions(seedHex, side, opponent, mode, hiSpeed) {
      $('seed').value = seedHex;
      $('playerSide').value = String(side);
      $('showOpponent').checked = Boolean(opponent);
      $('mode').value = MODES.includes(mode) ? mode : 'auto';
      if (hiSpeed != null) {
        const hs = Number(hiSpeed);
        if (Number.isFinite(hs) && hs >= 1 && hs <= 4) $('hiSpeed').value = String(hs);
      }
      return applyOptions();
    },
    setTime(t) {
      stopClock();
      seekTo(t);
      return JSON.parse(state.viewer.state_json());
    },
    tick(now) {
      stepFrame(Number.isFinite(now) ? now : performance.now());
      return { transport: { playing: state.playing, time: state.time }, sfxPlayed: state.sfxPlayed };
    },
    setSpeed(value) {
      setSpeed(value);
      return state.speed;
    },
    setAbLoop(a, b) {
      setAbLoop(a, b);
      return { ...state.ab };
    },
    audio: () => ({
      kind: state.audioKind,
      src: state.audioSrc,
      ok: state.audioOk,
      pending: state.audioPending,
      playing: Boolean(state.audioSource),
      duration: state.audioBuffer?.duration ?? null,
      startOffset: state.audioStartOffset,
      context: state.audioCtx?.state ?? null,
      contextTime: state.audioCtx?.currentTime ?? null,
      sfxSet: state.sfxSet,
      sfxLoaded: state.sfxBuffers.size,
      sfxPlayed: state.sfxPlayed,
      useSongAudio: state.useSongAudio,
      useSfx: state.useSfx,
    }),
    setSfxSet(name) {
      state.sfxSet = String(name);
      $('sfxSet').value = state.sfxSet;
      return loadSfxSet(state.sfxSet).then(() => state.sfxBuffers.size);
    },
    events: () =>
      state.viewer && typeof state.viewer.events_json === 'function'
        ? JSON.parse(state.viewer.events_json(0))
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
      source: state.librarySource,
      total: state.songs.length,
      shown: filteredSongs().length,
      charts: state.songs.reduce((sum, song) => sum + Object.keys(song.charts).length, 0),
      type4: type4ChartCount(),
      audio: state.songs.filter((song) => song.audio).length,
      sfxSets: Object.keys(state.sfxManifest?.sets || {}).length,
      root: state.library?.fumens_root ?? state.library?.charts_root ?? null,
    }),
    songs: () =>
      state.songs.map((song) => ({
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
    song: (id) => findSong(id) ?? null,
    validateCapture(observationsJson, frameOffset = 0) {
      const report = JSON.parse(state.viewer.validate_capture(observationsJson, frameOffset));
      state.eventCursor = null;
      updateHud();
      drawTimeline();
      return report;
    },
    validateRouteCapture(observationsJson) {
      const report = JSON.parse(state.viewer.validate_route_capture(observationsJson));
      state.eventCursor = null;
      updateHud();
      drawTimeline();
      return report;
    },
    seekTo,
    play: startClock,
    pause: stopClock,
    options: () => (state.loaded ? state.loaded.options : null),
    status: () => state.lastStatus,
    skin: () => state.skin,
    openSettings: (open = true) => setSettingsOpen(Boolean(open)),
  };

  await handleUrlParams();
  requestAnimationFrame(frame);
}

async function handleUrlParams() {
  const params = new URLSearchParams(window.location.search);
  const mode = params.get('mode');
  if (mode && MODES.includes(mode)) $('mode').value = mode;
  if (params.has('side')) $('playerSide').value = params.get('side') === '1' ? '1' : '0';
  if (params.has('seed')) $('seed').value = params.get('seed');
  if (params.has('opponent')) $('showOpponent').checked = params.get('opponent') !== '0';
  if (params.get('settings') === '1') setSettingsOpen(true);
  if (params.has('speed')) setSpeed(params.get('speed'));
  if (params.has('hispeed')) {
    const hs = Number(params.get('hispeed'));
    if (Number.isFinite(hs) && hs >= 1 && hs <= 4) $('hiSpeed').value = String(hs);
  }
  if (params.has('q')) {
    $('search').value = params.get('q');
    state.filters.query = $('search').value;
  }
  if (params.has('version')) {
    $('versionFilter').value = params.get('version');
    state.filters.version = $('versionFilter').value;
  }
  if (params.has('diffFilter')) {
    $('diffFilter').value = params.get('diffFilter');
    state.filters.diff = $('diffFilter').value;
  }
  if (params.has('sort')) {
    $('sort').value = params.get('sort');
    state.filters.sort = $('sort').value;
  }
  if (params.has('q') || params.has('version') || params.has('diffFilter') || params.has('sort')) {
    renderLibrary();
  }
  await applyOptions();

  try {
    if (params.has('chart')) {
      await loadChartFromPath(params.get('chart'));
    } else if (params.has('song')) {
      const song = findSong(params.get('song'));
      if (song) {
        const diff = params.get('diff');
        await loadSong(song, diff && song.charts[diff] ? diff : preferredDiff(song));
      }
    }
  } catch (error) {
    setStatus('载入失败：' + errorText(error), true, true);
  }
  if (params.has('t')) seekTo(Number(params.get('t')));
  if (params.get('playing') === '1') startClock();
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
  stepFrame(now);
}

/// One clock/scene/SFX update. The rAF loop calls this; the debug API can call it manually on
/// headless pages where Chromium throttles animation frames.
function stepFrame(now) {
  if (!state.viewer) return;

  if (state.playing) {
    if (state.audioBuffer && state.audioSource && state.time >= 0) {
      state.time = audioClockTime();
    } else {
      const last = state.lastNow || now;
      const dt = clamp((now - last) / 1000, 0, 0.25);
      state.time += dt * state.speed;
      state.lastNow = now;
    }

    if (state.audioPending && state.audioBuffer && state.time >= 0) {
      state.audioPending = false;
      startAudioAt(state.time);
    }

    if (state.ab.a != null && state.ab.b != null && state.time >= state.ab.b) {
      seekTo(state.ab.a, true);
    } else if (state.time >= state.end) {
      state.time = state.end;
      stopClock();
    } else if (state.time < state.first) {
      state.time = state.first;
    }
  }

  state.viewer.advance(state.time);
  pollJudgements();
  drawTimeline();

  state.frames += 1;
  if (now - state.fpsAt >= 500) {
    const fps = (state.frames * 1000) / Math.max(1, now - state.fpsAt);
    state.fps = fps;
    state.frames = 0;
    state.fpsAt = now;
    $('hudFps').textContent = Math.round(fps) + ' fps';
  }
  if (now - state.hudAt >= 100) {
    state.hudAt = now;
    updateHud();
  }
}

function startClock() {
  if (!state.loaded) return;
  if (state.time >= state.end - 1e-6) seekTo(state.first, true);
  state.playing = true;
  state.lastNow = performance.now();
  ensureAudioContext();
  ensureSfxLoaded();
  if (state.audioBuffer) {
    if (state.time >= 0) startAudioAt(state.time);
    else state.audioPending = true;
  }
  updateTransport();
}

function stopClock() {
  state.playing = false;
  stopAudioSource();
  updateTransport();
}

function seekTo(time, keepPlaying = false) {
  if (!state.loaded) return;
  state.time = clamp(Number.isFinite(time) ? time : state.first, state.first, state.end);
  if (state.audioBuffer) {
    if (state.time < 0) {
      stopAudioSource();
      state.audioPending = state.playing;
    } else if (state.playing) {
      startAudioAt(state.time);
    } else {
      stopAudioSource();
      state.audioStartOffset = Math.max(
        0,
        Math.min(state.time - state.audioOffset, state.audioBuffer.duration),
      );
      state.audioStartCtx = state.audioCtx ? state.audioCtx.currentTime : 0;
      state.audioPending = false;
    }
  }
  state.eventCursor = null;
  state.lastNow = performance.now();
  state.viewer.advance(state.time);
  updateHud();
  drawTimeline();
  if (keepPlaying && !state.playing) startClock();
}

function seekBy(delta) {
  if (!state.loaded) return;
  seekTo(state.time + delta);
}

function updateTransport() {
  const loaded = Boolean(state.loaded);
  $('playPause').disabled = !loaded;
  $('restart').disabled = !loaded;
  $('stop').disabled = !loaded;
  $('abLoop').disabled = !loaded;
  $('playPause').textContent = state.playing ? '❚❚' : '▶';
  $('playPause').setAttribute('aria-label', state.playing ? '暂停' : '播放');
  $('abLoop').classList.toggle('on', state.ab.a != null && state.ab.b != null);
  $('timeLabel').textContent = `${formatClock(state.time)} / ${formatClock(state.end)}`;
  $('timelineStats').textContent = state.density
    ? `${state.density.bins} bins · ${state.density.total} objects`
    : '—';
}

// ---------------------------------------------------------------- chart loading

async function loadChartText(text, name) {
  if (!state.viewer) throw new Error('renderer not ready');
  stopClock();
  if (state.audioKind === 'song') clearAudio();
  state.eventCursor = null;
  syncOptionsBeforeLoad();
  setStatus('解析谱面…');
  await nextFrame();
  let loaded;
  try {
    loaded = JSON.parse(state.viewer.set_chart(text, name));
    state.viewer.set_speed(state.speed);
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
  refreshDensity();
  updateTrackLabel();
  setStatus(`已载入 ${name} · ${loaded.info.notes} 个对象`, false);
  return loaded;
}

async function loadChartFromPath(path, meta = null) {
  const response = await fetch('/api/chart?path=' + encodeURIComponent(path), { cache: 'no-store' });
  if (!response.ok) {
    throw new Error(`HTTP ${response.status}: ${(await response.text()).slice(0, 200)}`);
  }
  const text = await response.text();
  const name = path.split('/').pop() || path;
  if (!meta) {
    const found = findSongByPath(path);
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
      markSelection();
    }
  }
  state.trackMeta = meta;
  const loaded = await loadChartText(text, name);
  return loaded;
}

async function loadSong(song, diff) {
  if (!song) return null;
  const target = diff && song.charts[diff] ? diff : preferredDiff(song);
  if (!target) return null;
  const chart = song.charts[target];
  state.selection = { id: song.id, diff: target };
  state.trackMeta = {
    id: song.id,
    title: song.title,
    artist: song.artist,
    diff: target,
    level: chart.level ?? null,
    path: chart.path,
  };
  markSelection();
  updateTrackLabel();
  const row = document.querySelector(`.song[data-song="${cssEscape(song.id)}"]`);
  if (row) row.scrollIntoView({ block: 'nearest' });
  try {
    const loaded = await loadChartFromPath(chart.path, state.trackMeta);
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
    const options = readOptions();
    state.viewer.set_options(options.seed, options.side, options.opponent, options.mode, options.hiSpeed);
  } catch {
    /* an invalid seed keeps the previous viewer options; set_chart reports no error for that */
  }
}

function applyLoaded(loaded, keepTime = false) {
  state.loaded = loaded;
  state.first = loaded.first_time;
  state.end = loaded.end_time;
  if (!keepTime) state.time = loaded.time;
  state.time = clamp(state.time, state.first, state.end);
  state.hud = null;
  state.eventCursor = null;

  $('playPause').disabled = false;
  $('restart').disabled = false;
  $('stop').disabled = false;
  $('abLoop').disabled = false;
  $('empty').classList.add('hidden');

  $('seed').value = loaded.options.seed_hex;
  $('playerSide').value = String(loaded.options.player_side);
  $('hiSpeed').value = String(loaded.options.hi_speed ?? 1);
  $('showOpponent').checked = loaded.options.show_opponent;
  $('mode').value = loaded.options.mode;

  updateInfo(loaded);
  updateModeUi();
  updateTrackLabel();
  updateHud();
  updateTransport();
  drawTimeline();
}

function updateTrackLabel() {
  if (state.trackMeta) {
    const meta = state.trackMeta;
    const diff = meta.diff
      ? ` · ${DIFF_NAMES[meta.diff] || meta.diff}${meta.level != null ? ' ' + meta.level : ''}`
      : '';
    $('trackTitle').textContent = meta.title + diff;
    $('trackSub').textContent = [meta.artist, meta.id, meta.path].filter(Boolean).join(' · ');
    $('hudTrack').textContent = meta.title + diff;
  } else if (state.loaded) {
    $('trackTitle').textContent = state.loaded.name;
    $('trackSub').textContent = `type ${state.loaded.info.format_type} · ${state.loaded.info.notes} objects · ${formatClock(state.loaded.end_time - state.loaded.first_time)}`;
    $('hudTrack').textContent = state.loaded.name;
  } else {
    $('trackTitle').textContent = '未载入谱面';
    $('trackSub').textContent = '从左侧曲库选择一首歌';
    $('hudTrack').textContent = '';
  }
}

function updateInfo(loaded) {
  const info = loaded.info;
  const list = $('chartInfo');
  list.replaceChildren();
  const add = (label, value) => {
    const dt = document.createElement('dt');
    dt.textContent = label;
    const dd = document.createElement('dd');
    dd.textContent = value;
    list.append(dt, dd);
  };

  add('文件', loaded.name);
  add('格式', `type ${info.format_type} · ${(info.length_ms / 1000).toFixed(2)} s`);
  add('对象', `${info.notes}（tap ${info.kinds.tap} / long ${info.kinds.long} / slide ${info.kinds.slide} / switch ${info.kinds.switch_long}）`);
  add('两侧', `side 0: ${info.sides[0]} · side 1: ${info.sides[1]}`);
  add('顶部', String(info.top));
  add('源 / 反弹', `${info.sources} / ${info.reflected}`);
  add('随机 lane', String(info.random_lane));
  add('BPM', `${info.start_bpm} 起始 · ${info.min_bpm}–${info.max_bpm}`);
  add('事件', `BPM ${info.bpm_changes} · 时间标记 ${info.time_markers}`);
  add('SO 点', String(info.so_points));
  add('种子 / 本地侧', `${loaded.options.seed_hex} / side ${loaded.options.player_side}`);

  const warn = $('type4Warn');
  if (info.has_switch_long) {
    warn.textContent =
      '含 type 4 开关长条：模拟器按单源描述实现，尚无原版对拍样本；参考模拟器 rbsimulator 把 type 4 当作滑动。';
    warn.classList.remove('hidden');
  } else {
    warn.classList.add('hidden');
  }
}

/// Load the optional atlas exported from the original game. It is served from a read-only
/// directory outside the repo; a 404 simply keeps the geometry fallback.
async function loadSkin() {
  try {
    const metaResponse = await fetch('/skin/atlas.json', { cache: 'no-store' });
    if (!metaResponse.ok) return;
    const manifest = await metaResponse.text();
    const imageResponse = await fetch('/skin/atlas.png', { cache: 'no-store' });
    if (!imageResponse.ok) return;
    const bitmap = await createImageBitmap(await imageResponse.blob());
    const canvas = document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    if (!context) return;
    context.drawImage(bitmap, 0, 0);
    const image = context.getImageData(0, 0, bitmap.width, bitmap.height);
    const pixels = new Uint8Array(image.data.buffer);
    const report = JSON.parse(
      state.viewer.set_skin(manifest, pixels, bitmap.width, bitmap.height),
    );
    state.skin = report;
    $('skinBadge').textContent = `skin ${report.sprites}`;
    $('skinStats').textContent = `${report.sprites} sprites · ${bitmap.width}×${bitmap.height}`;
    $('useSkin').disabled = false;
    $('useSkin').checked = true;
    setStatus(`原版贴图已加载：${report.sprites} 个 sprite`);
  } catch (error) {
    $('skinStats').textContent = '未导出（几何示意）';
    console.warn('skin not loaded:', error);
  }
}

// ---------------------------------------------------------------- library

async function initLibrary() {
  try {
    const response = await fetch('/api/library', { cache: 'no-store' });
    if (response.ok) {
      const data = await response.json();
      if (Array.isArray(data.songs) && data.songs.length > 0) {
        state.library = data;
        state.librarySource = 'arcade';
        state.sfxManifest = data.sfx || null;
        state.songs = data.songs.map(prepareSong);
        $('librarySource').textContent = data.data_version || '原版曲库';
        populateSfxSets();
        $('libraryStats').textContent = `${state.songs.length} 首 · ${chartCount()} 谱面 · ${jacketCount()} 曲绘 · ${audioCount()} 音频 · ${type4ChartCount()} type 4`;
        renderLibrary();
        return;
      }
    }
  } catch {
    /* fall through to the plain file list */
  }

  try {
    const response = await fetch('/api/charts', { cache: 'no-store' });
    if (!response.ok) return;
    const data = await response.json();
    const charts = Array.isArray(data.charts) ? data.charts : [];
    state.librarySource = 'files';
    state.songs = charts.map((entry) => {
      const path = typeof entry === 'string' ? entry : entry.path;
      return prepareSong({
        id: path,
        title: path,
        artist: '',
        version: 0,
        version_name: 'file',
        jacket: null,
        charts: { x: { path, level: null } },
        chart_only: true,
      });
    });
    $('librarySource').textContent = '文件列表';
    $('libraryStats').textContent = `${state.songs.length} 个 JSON（未导出原版曲库）`;
    renderLibrary();
  } catch {
    // Static hosting: the file picker and drag/drop remain the entry points.
    $('librarySource').textContent = '';
    $('libraryStats').textContent = '未导出曲库';
    renderLibrary();
  }
}

function prepareSong(song) {
  const levels = Object.values(song.charts || {})
    .map((chart) => chart.level)
    .filter((level) => Number.isFinite(level));
  const hasType4 = Object.values(song.charts || {}).some((chart) => chart.type4);
  const search = [
    song.title,
    song.artist,
    song.id,
    song.version_name,
    hasType4 ? 'type4 type 4 switch long' : '',
    ...Object.values(song.charts || {}).map((chart) => chart.path),
  ]
    .filter(Boolean)
    .join(' ')
    .toLocaleLowerCase();
  return {
    ...song,
    charts: song.charts || {},
    search,
    hasType4,
    hasAudio: Boolean(song.audio),
    maxLevel: levels.length ? Math.max(...levels) : 0,
  };
}

function chartCount() {
  return state.songs.reduce((sum, song) => sum + Object.keys(song.charts).length, 0);
}

function jacketCount() {
  return state.songs.filter((song) => song.cover).length;
}

function audioCount() {
  return state.songs.filter((song) => song.audio).length;
}

function type4ChartCount() {
  return state.songs.reduce(
    (sum, song) => sum + Object.values(song.charts).filter((chart) => chart.type4).length,
    0,
  );
}

function preferredDiff(song) {
  for (const diff of ['h', 'w', 'm', 'b', 's']) {
    if (song.charts[diff]) return diff;
  }
  return Object.keys(song.charts)[0] ?? null;
}

function findSong(id) {
  if (!id) return null;
  return (
    state.songs.find((song) => song.id === id) ??
    state.songs.find((song) => song.id.toLowerCase() === String(id).toLowerCase()) ??
    null
  );
}

function findSongByPath(path) {
  for (const song of state.songs) {
    for (const [diff, chart] of Object.entries(song.charts)) {
      if (chart.path === path) return { song, diff };
    }
  }
  return null;
}

function filteredSongs() {
  const query = state.filters.query.trim().toLocaleLowerCase();
  let list = state.songs;
  if (query) list = list.filter((song) => song.search.includes(query));
  if (state.filters.version) {
    list = list.filter((song) => String(song.version) === state.filters.version);
  }
  if (state.filters.diff === 't4') {
    list = list.filter((song) => song.hasType4);
  } else if (state.filters.diff) {
    list = list.filter((song) => Boolean(song.charts[state.filters.diff]));
  }
  list = [...list];
  switch (state.filters.sort) {
    case 'level':
      list.sort((a, b) => b.maxLevel - a.maxLevel || collator.compare(a.title, b.title));
      break;
    case 'id':
      list.sort((a, b) => (a.music_id ?? 9999) - (b.music_id ?? 9999));
      break;
    case 'new':
      list.sort((a, b) => (b.music_id ?? -1) - (a.music_id ?? -1));
      break;
    default:
      list.sort(
        (a, b) =>
          collator.compare(a.title, b.title) ||
          (a.music_id ?? 9999) - (b.music_id ?? 9999) ||
          a.id.localeCompare(b.id),
      );
  }
  return list;
}

let renderQueued = false;
function scheduleRender() {
  if (renderQueued) return;
  renderQueued = true;
  requestAnimationFrame(() => {
    renderQueued = false;
    renderLibrary();
  });
}

function renderLibrary() {
  const list = filteredSongs();
  const fragment = document.createDocumentFragment();
  for (const song of list) fragment.appendChild(songRow(song));
  $('songList').replaceChildren(fragment);
  $('libraryEmpty').classList.toggle('hidden', list.length > 0);
  const filtered = state.filters.query || state.filters.version || state.filters.diff;
  $('libraryCount').textContent = filtered
    ? `${list.length} / ${state.songs.length} 首`
    : `${state.songs.length} 首`;
  markSelection();
}

function songRow(song) {
  const row = document.createElement('article');
  row.className = 'song';
  row.dataset.song = song.id;
  row.tabIndex = 0;
  row.setAttribute('role', 'listitem');

  let jacket;
  const coverUrl = song.cover && song.dir
    ? '/library/cover/' + encodeURIComponent(song.dir)
    : song.jacket
      ? '/library/jacket/' + encodeURIComponent(song.jacket) + '.png'
      : null;
  if (coverUrl) {
    jacket = document.createElement('img');
    jacket.className = 'jacket';
    jacket.loading = 'lazy';
    jacket.alt = '';
    jacket.src = coverUrl;
    jacket.addEventListener('error', () => {
      const placeholder = document.createElement('div');
      placeholder.className = 'jacket';
      placeholder.textContent = song.id.slice(0, 4);
      jacket.replaceWith(placeholder);
    });
  } else {
    jacket = document.createElement('div');
    jacket.className = 'jacket';
    jacket.textContent = song.id.slice(0, 4);
  }

  const main = document.createElement('div');
  main.className = 'song-main';
  const title = document.createElement('div');
  title.className = 'song-title';
  title.textContent = song.title;
  if (song.title_source === 'chart_stem') title.title = '原版曲名缺失，使用谱面文件名';
  const artist = document.createElement('div');
  artist.className = 'song-artist';
  artist.textContent = song.artist || '—';
  const meta = document.createElement('div');
  meta.className = 'song-meta';
  meta.textContent = [song.id, song.version_name, song.hasType4 ? 'type 4' : null]
    .filter(Boolean)
    .join(' · ');
  main.append(title, artist, meta);

  const levels = document.createElement('div');
  levels.className = 'levels';
  const diffs = DIFFS.filter((diff) => song.charts[diff]);
  if (diffs.length === 0 && song.charts.x) diffs.push('x');
  for (const diff of diffs) {
    const chart = song.charts[diff];
    const button = document.createElement('button');
    button.type = 'button';
    button.className = diff === 'x' ? 'lv lv-none' : `lv lv-${diff}`;
    button.dataset.diff = diff;
    button.textContent = chart.level != null ? String(chart.level) : diff === 'x' ? '载入' : '–';
    button.title = diff === 'x' ? '载入谱面' : `${DIFF_NAMES[diff]} · level ${chart.level ?? '?'}`;
    if (chart.type4) {
      button.classList.add('lv-type4');
      button.title += ' · type 4（开关长条）';
    }
    levels.appendChild(button);
  }

  row.append(jacket, main, levels);
  return row;
}

function markSelection() {
  const selected = state.selection;
  for (const row of $('songList').children) {
    row.classList.toggle('active', Boolean(selected && row.dataset.song === selected.id));
  }
}

function chartPathFromSong(song, diff) {
  return song?.charts?.[diff]?.path ?? null;
}

// ---------------------------------------------------------------- options

function readOptions() {
  const seedText = $('seed').value.trim();
  const seed = seedText.startsWith('0x') || seedText.startsWith('0X')
    ? Number.parseInt(seedText.slice(2), 16)
    : Number(seedText);
  if (!Number.isFinite(seed) || seed < 0 || seed > 0xffffffff) {
    throw new Error('种子必须是 0…0xffffffff 之间的整数');
  }
  return {
    seed: seed >>> 0,
    side: Number($('playerSide').value) === 1 ? 1 : 0,
    opponent: $('showOpponent').checked,
    mode: $('mode').value,
    hiSpeed: Number($('hiSpeed').value) || 1,
  };
}

async function applyOptions() {
  updateModeUi();
  if (!state.viewer) return JSON.parse(JSON.stringify({ loaded: false }));
  let options;
  try {
    options = readOptions();
  } catch (error) {
    setStatus(errorText(error), true);
    return JSON.parse(state.viewer.loaded_json());
  }
  const time = state.loaded ? state.time : 0;
  const wasPlaying = state.playing;
  if (wasPlaying) stopClock();
  try {
    const loaded = JSON.parse(
      state.viewer.set_options(options.seed, options.side, options.opponent, options.mode, options.hiSpeed),
    );
    state.viewer.set_speed(state.speed);
    if (state.loaded) {
      applyLoaded(loaded, true);
      state.time = clamp(time, state.first, state.end);
      state.viewer.advance(state.time);
      updateHud();
      drawTimeline();
      if (wasPlaying) startClock();
    } else {
      $('modeBadge').textContent = options.mode;
      $('modeBadge').classList.toggle('accent', options.mode !== 'preview');
    }
    return loaded;
  } catch (error) {
    setStatus('选项应用失败：' + errorText(error), true, true);
    return JSON.parse(state.viewer.loaded_json());
  }
}

function updateModeUi() {
  const mode = $('mode').value;
  $('showOpponent').disabled = mode === 'preview';
  $('runToEnd').disabled = !state.loaded || mode === 'preview';
  $('modeBadge').textContent = mode;
  $('modeBadge').classList.toggle('accent', mode !== 'preview');
  $('modeHint').textContent =
    mode === 'auto'
      ? 'AutoPlay：双侧对象都在到达帧判定为 JUST，长条/开关长条全程保持，分数与量表按完美演奏累计；默认模式，用于预览和与原版对拍。'
      : mode === 'game'
        ? '真实 rbsim::Sim，不注入本地触摸：本地对象按原版 MISS 规则消失；对面默认每个对象准时命中。'
        : '仅用于读谱：所有对象按谱面 start 生成，不判定、不消失，双侧同时绘制；不代表游戏规则。';
}

// ---------------------------------------------------------------- HUD / timeline

function updateHud() {
  if (!state.viewer || !state.loaded) {
    updateTransport();
    return;
  }
  let hud;
  try {
    hud = JSON.parse(state.viewer.state_json());
  } catch {
    return;
  }
  state.hud = hud;
  if (!hud.loaded) return;

  $('timeLabel').textContent = `${formatClock(state.time)} / ${formatClock(state.end)}`;
  $('hudTime').textContent = formatTime(state.time);
  $('hudSub').textContent = `frame ${hud.frame} · BPM ${Number.isFinite(hud.bpm) ? hud.bpm.toFixed(2) : '—'} · ${state.playing ? 'playing' : 'paused'}`;
  const local = hud.visible?.local ?? 0;
  const opponent = hud.visible?.opponent ?? 0;
  $('hudNotes').textContent = `visible ${local + opponent}`;
  $('hash').textContent = hud.hash || '—';
  $('events').textContent = hud.game ? String(hud.game.events) : '—';
  $('modeBadge').textContent = hud.options.mode;
  updateTransport();
}

function formatTime(time) {
  const negative = time < 0;
  let ms = Math.round(Math.abs(time) * 1000);
  const minutes = Math.floor(ms / 60000);
  ms -= minutes * 60000;
  const seconds = Math.floor(ms / 1000);
  const millis = ms % 1000;
  return `${negative ? '-' : ''}${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}.${String(millis).padStart(3, '0')}`;
}

function formatClock(time) {
  const negative = time < 0;
  let cs = Math.round(Math.abs(time) * 100);
  const minutes = Math.floor(cs / 6000);
  cs -= minutes * 6000;
  const seconds = Math.floor(cs / 100);
  const centis = cs % 100;
  return `${negative ? '-' : ''}${minutes}:${String(seconds).padStart(2, '0')}.${String(centis).padStart(2, '0')}`;
}

function refreshDensity() {
  if (!state.loaded) {
    state.density = null;
    updateTransport();
    drawTimeline();
    return;
  }
  let data = null;
  try {
    if (typeof state.viewer.timeline_json === 'function') {
      data = JSON.parse(state.viewer.timeline_json(480));
    }
  } catch (error) {
    console.warn('timeline_json failed:', error);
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
  drawTimeline();
}

function densityFromChart(chart, first, end, bins) {
  const counts = new Array(bins).fill(0);
  const span = Math.max(1e-9, end - first);
  for (const note of chart.notes || []) {
    const time = (Number(note.starttime) + Number(note.flytime || 0)) / 1000;
    const index = Math.floor(((time - first) / span) * bins);
    if (index >= 0 && index < bins) counts[index] += 1;
  }
  return { bins, first_time: first, end_time: end, counts };
}

function sizeTimeline() {
  const wrap = $('timelineWrap');
  const canvas = $('timeline');
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = Math.max(1, Math.round(wrap.clientWidth * dpr));
  const h = Math.max(1, Math.round(wrap.clientHeight * dpr));
  if (canvas.width === w && canvas.height === h) return;
  canvas.width = w;
  canvas.height = h;
}

function timeAtX(x, width) {
  const first = state.first;
  const end = state.end;
  return first + clamp(x / Math.max(1, width), 0, 1) * (end - first);
}

function xAtTime(time, width) {
  const span = Math.max(1e-9, state.end - state.first);
  return clamp((time - state.first) / span, 0, 1) * width;
}

function drawTimeline() {
  const canvas = $('timeline');
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const width = canvas.width;
  const height = canvas.height;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  ctx.clearRect(0, 0, width, height);

  ctx.fillStyle = '#0a0d14';
  ctx.fillRect(0, 0, width, height);

  if (!state.density || !Array.isArray(state.density.counts) || state.density.counts.length === 0) {
    ctx.strokeStyle = '#202533';
    ctx.lineWidth = Math.max(1, dpr);
    ctx.beginPath();
    ctx.moveTo(0, height / 2);
    ctx.lineTo(width, height / 2);
    ctx.stroke();
    return;
  }

  const counts = state.density.counts;
  const bins = counts.length;
  const max = Math.max(1, state.density.max || 1);
  const logMax = Math.log1p(max);
  const baseline = height - 7 * dpr;
  const usable = Math.max(4 * dpr, baseline - 3 * dpr);
  const barW = width / bins;
  const gap = Math.min(dpr, barW * 0.35);

  // Shade the A-B region under the bars.
  if (state.ab.a != null && state.ab.b != null && state.ab.b > state.ab.a) {
    const x1 = xAtTime(state.ab.a, width);
    const x2 = xAtTime(state.ab.b, width);
    ctx.fillStyle = 'rgba(255, 179, 71, 0.10)';
    ctx.fillRect(x1, 0, x2 - x1, height);
  }

  for (let i = 0; i < bins; i += 1) {
    const count = counts[i];
    if (!count) continue;
    const t = state.first + ((i + 0.5) / bins) * (state.end - state.first);
    const norm = Math.log1p(count) / logMax;
    const barH = 2 * dpr + norm * usable;
    const x = i * barW;
    ctx.fillStyle = t <= state.time ? '#ffb347' : '#3a4154';
    ctx.fillRect(x, baseline - barH, Math.max(1, barW - gap), barH);
  }

  // A / B markers.
  if (state.ab.a != null) {
    const x = xAtTime(state.ab.a, width);
    ctx.fillStyle = '#7ed957';
    ctx.fillRect(x, 0, 2 * dpr, height);
    ctx.font = `${10 * dpr}px monospace`;
    ctx.fillText('A', Math.min(width - 10 * dpr, x + 4 * dpr), 11 * dpr);
  }
  if (state.ab.b != null) {
    const x = xAtTime(state.ab.b, width);
    ctx.fillStyle = '#ff6b6b';
    ctx.fillRect(x, 0, 2 * dpr, height);
    ctx.font = `${10 * dpr}px monospace`;
    ctx.fillText('B', Math.max(0, x - 12 * dpr), 11 * dpr);
  }

  if (state.hoverTime != null && !state.timelineDragging) {
    const x = xAtTime(state.hoverTime, width);
    ctx.fillStyle = 'rgba(255,255,255,0.18)';
    ctx.fillRect(x, 0, Math.max(1, dpr), height);
  }

  // Playhead.
  const px = xAtTime(state.time, width);
  ctx.fillStyle = '#55d6e8';
  ctx.fillRect(px - Math.max(1, dpr), 0, Math.max(2, 2 * dpr), height);
  ctx.beginPath();
  ctx.moveTo(px - 4 * dpr, 0);
  ctx.lineTo(px + 4 * dpr, 0);
  ctx.lineTo(px, 5 * dpr);
  ctx.closePath();
  ctx.fill();
}

function timelineTime(event, wrap) {
  const rect = wrap.getBoundingClientRect();
  return state.first + clamp((event.clientX - rect.left) / Math.max(1, rect.width), 0, 1) * (state.end - state.first);
}

function updateTimelineTip(event, wrap) {
  if (!state.loaded) return;
  const rect = wrap.getBoundingClientRect();
  const x = clamp(event.clientX - rect.left, 0, rect.width);
  state.hoverTime = timeAtX(x, rect.width);
  const tip = $('timelineTip');
  tip.textContent = formatClock(state.hoverTime);
  tip.style.left = `${clamp(x, 36, rect.width - 36)}px`;
  tip.classList.remove('hidden');
}

function hideTimelineTip() {
  state.hoverTime = null;
  $('timelineTip').classList.add('hidden');
}

// ---------------------------------------------------------------- A-B loop

function cycleAb() {
  if (!state.loaded) return;
  const time = state.time;
  if (state.ab.a == null) {
    state.ab.a = time;
    state.ab.b = null;
    setStatus(`A = ${formatClock(time)}；再点一次设置 B`);
  } else if (state.ab.b == null) {
    if (time <= state.ab.a + 0.05) {
      state.ab.a = time;
      setStatus(`A 已更新为 ${formatClock(time)}；再点一次设置 B`);
    } else {
      state.ab.b = time;
      setStatus(`A–B 循环：${formatClock(state.ab.a)} – ${formatClock(state.ab.b)}`);
    }
  } else {
    state.ab.a = null;
    state.ab.b = null;
    setStatus('已清除 A–B 循环');
  }
  updateTransport();
  drawTimeline();
}

function setAbLoop(a, b) {
  if (a == null || b == null) {
    state.ab.a = null;
    state.ab.b = null;
  } else {
    const lo = clamp(Math.min(a, b), state.first, state.end);
    const hi = clamp(Math.max(a, b), state.first, state.end);
    state.ab.a = lo;
    state.ab.b = hi > lo + 0.01 ? hi : lo + 0.01;
  }
  updateTransport();
  drawTimeline();
}

// ---------------------------------------------------------------- audio

function ensureAudioContext() {
  if (!state.audioCtx) {
    const Ctx = window.AudioContext || window.webkitAudioContext;
    if (!Ctx) return null;
    state.audioCtx = new Ctx();
  }
  if (state.audioCtx.state === 'suspended') {
    state.audioCtx.resume().catch(() => {});
  }
  return state.audioCtx;
}

function loadAudioFile(file) {
  const token = ++state.audioToken;
  file
    .arrayBuffer()
    .then((buffer) => loadAudioBuffer(buffer, 'file', file.name, null, token))
    .catch((error) => setStatus('临时音频读取失败：' + errorText(error), true));
}

function loadSongAudio(song) {
  if (!state.useSongAudio || !song?.audio || !song.dir) return null;
  const url = '/library/audio/' + encodeURIComponent(song.dir) + '.ogg';
  const token = ++state.audioToken;
  return fetch(url, { cache: 'force-cache' })
    .then((response) => {
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      return response.arrayBuffer();
    })
    .then((buffer) => loadAudioBuffer(buffer, 'song', song.title, url, token))
    .catch((error) => {
      if (token !== state.audioToken) return;
      state.audioOk = false;
      setStatus(`${song.title} 曲目音频加载失败，使用墙钟`, true);
      console.warn('song audio:', error);
    });
}

async function loadAudioBuffer(arrayBuffer, kind, label, src, token) {
  const ctx = ensureAudioContext();
  if (!ctx) return;
  try {
    const buffer = await ctx.decodeAudioData(arrayBuffer);
    if (token !== state.audioToken) return;
    stopAudioSource();
    state.audioBuffer = buffer;
    state.audioKind = kind;
    state.audioSrc = src;
    state.audioOk = true;
    state.audioPending = false;
    state.audioStartOffset = Math.max(0, Math.min(state.time, buffer.duration));
    state.audioStartCtx = ctx.currentTime;
    if (state.playing) startAudioAt(state.time);
  } catch (error) {
    if (token !== state.audioToken) return;
    state.audioOk = false;
    setStatus(`${label} 音频解码失败，使用墙钟：${errorText(error)}`, true);
  }
}

function audioClockTime() {
  if (!state.audioCtx) return state.time;
  return (
    state.audioStartOffset +
    (state.audioCtx.currentTime - state.audioStartCtx) * state.speed +
    state.audioOffset
  );
}

function startAudioAt(time) {
  const ctx = ensureAudioContext();
  const buffer = state.audioBuffer;
  if (!ctx || !buffer) return;
  stopAudioSource();
  if (time < 0) {
    state.audioPending = true;
    return;
  }
  const offset = Math.max(0, Math.min(time - state.audioOffset, buffer.duration));
  const source = ctx.createBufferSource();
  source.buffer = buffer;
  source.playbackRate.value = state.speed;
  source.connect(ctx.destination);
  source.onended = () => {
    if (state.audioSource === source) state.audioSource = null;
  };
  source.start(0, offset);
  state.audioSource = source;
  state.audioStartOffset = offset;
  state.audioStartCtx = ctx.currentTime;
  state.audioPending = false;
}

function stopAudioSource() {
  const source = state.audioSource;
  state.audioSource = null;
  if (source) {
    try {
      source.onended = null;
      source.stop();
    } catch {
      /* already stopped */
    }
    source.disconnect();
  }
}

function clearAudio() {
  state.audioToken += 1;
  stopAudioSource();
  state.audioBuffer = null;
  state.audioSrc = null;
  state.audioKind = null;
  state.audioOk = false;
  state.audioPending = false;
}

function setSpeed(value) {
  const speed = Number(value);
  if (!Number.isFinite(speed) || speed <= 0) return;
  if (state.playing && state.audioSource) {
    const now = audioClockTime();
    stopAudioSource();
    state.speed = speed;
    $('speed').value = String(speed);
    state.time = clamp(now, state.first, state.end);
    startAudioAt(state.time);
  } else {
    state.speed = speed;
    $('speed').value = String(speed);
  }
  if (state.viewer) state.viewer.set_speed(speed);
  state.lastNow = performance.now();
}

function populateSfxSets() {
  const sets = Object.keys(state.sfxManifest?.sets || {});
  const select = $('sfxSet');
  select.replaceChildren();
  for (const set of sets) {
    const option = document.createElement('option');
    option.value = set;
    option.textContent = set;
    select.appendChild(option);
  }
  if (sets.length === 0) {
    select.disabled = true;
    $('useSfx').checked = false;
    $('useSfx').disabled = true;
    state.useSfx = false;
    $('audioHint').textContent =
      '未导出打击音：先运行 scripts/export_library.py（需要 ffmpeg）。曲目音频仍会从曲包的 audio.ogg 加载。';
    return;
  }
  select.disabled = false;
  $('useSfx').disabled = false;
  if (!sets.includes(state.sfxSet)) {
    state.sfxSet = sets.includes('default1') ? 'default1' : sets[0];
  }
  select.value = state.sfxSet;
}

async function loadSfxSet(set) {
  const manifest = state.sfxManifest?.sets?.[set];
  const ctx = ensureAudioContext();
  if (!manifest || !ctx) {
    state.sfxBuffers = new Map();
    return;
  }
  const token = ++state.sfxToken;
  const entries = await Promise.all(
    Object.entries(manifest).map(async ([key, file]) => {
      try {
        const response = await fetch('/library/sfx/' + encodeURIComponent(file), {
          cache: 'force-cache',
        });
        if (!response.ok) return null;
        const data = await response.arrayBuffer();
        const buffer = await ctx.decodeAudioData(data);
        return [key, buffer];
      } catch {
        return null;
      }
    }),
  );
  if (state.sfxToken !== token) return;
  state.sfxBuffers = new Map(entries.filter(Boolean));
  state.sfxSet = set;
}

function ensureSfxLoaded() {
  if (!state.useSfx || state.sfxBuffers.size > 0 || state.sfxLoading) return;
  state.sfxLoading = loadSfxSet(state.sfxSet).finally(() => {
    state.sfxLoading = null;
  });
}

function pollJudgements() {
  if (!state.loaded || !state.viewer || typeof state.viewer.events_json !== 'function') return;
  let data;
  try {
    data = JSON.parse(state.viewer.events_json(state.eventCursor ?? 0));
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
  for (const row of data.events) playEvent(row);
  state.eventCursor = data.total;
}

function playEvent(row) {
  if (!state.useSfx || !state.audioCtx || state.sfxBuffers.size === 0) return;
  const [, player, , kind, grade] = row;
  let key = null;
  if (kind === 'hit') key = ['just', 'great', 'good'][grade] ?? null;
  else if (kind === 'tail-keep') key = 'long_end';
  else if (kind === 'point-keep') key = 'just';
  if (!key) return;
  let buffer = state.sfxBuffers.get(key) || null;
  if (!buffer && key === 'long_end') buffer = state.sfxBuffers.get('just') || null;
  if (!buffer) return;
  if (player === 1 && kind === 'hit') {
    buffer = state.sfxBuffers.get('rival') || buffer;
  }
  const ctx = state.audioCtx;
  const source = ctx.createBufferSource();
  source.buffer = buffer;
  const gain = ctx.createGain();
  gain.gain.value = player === 0 ? 0.75 : 0.45;
  source.connect(gain).connect(ctx.destination);
  source.start();
  state.sfxPlayed += 1;
}

// ---------------------------------------------------------------- settings

function setSettingsOpen(open) {
  state.settingsOpen = Boolean(open);
  $('settingsPanel').classList.toggle('hidden', !state.settingsOpen);
  $('settingsToggle').setAttribute('aria-expanded', String(state.settingsOpen));
}

function toggleLibrary() {
  const collapsed = document.body.classList.toggle('library-collapsed');
  state.libraryCollapsed = collapsed;
  $('libraryToggle').textContent = collapsed ? '›' : '‹';
  requestAnimationFrame(() => {
    sizeCanvas();
    sizeTimeline();
    drawTimeline();
  });
}

// ---------------------------------------------------------------- UI wiring

function bindUi() {
  $('openChart').addEventListener('click', () => $('chartFile').click());
  $('chartFile').addEventListener('change', async () => {
    const file = $('chartFile').files?.[0];
    if (!file) return;
    try {
      state.trackMeta = null;
      state.selection = null;
      markSelection();
      await loadChartText(await file.text(), file.name);
    } catch {
      /* the status line already shows the error */
    }
  });

  $('playPause').addEventListener('click', () => {
    if (!state.loaded) {
      $('chartFile').click();
      return;
    }
    if (state.playing) stopClock();
    else startClock();
  });
  $('restart').addEventListener('click', () => seekTo(state.first));
  $('stop').addEventListener('click', () => {
    stopClock();
    seekTo(state.first);
  });
  $('abLoop').addEventListener('click', cycleAb);
  $('speed').addEventListener('change', () => setSpeed($('speed').value));

  const wrap = $('timelineWrap');
  wrap.addEventListener('pointerdown', (event) => {
    if (!state.loaded) return;
    event.preventDefault();
    try {
      wrap.setPointerCapture(event.pointerId);
    } catch {
      /* synthetic events and some pointer types have no capture target */
    }
    state.timelineDragging = true;
    state.wasPlaying = state.playing;
    if (state.playing) stopClock();
    seekTo(timelineTime(event, wrap));
    updateTimelineTip(event, wrap);
  });
  wrap.addEventListener('pointermove', (event) => {
    if (!state.loaded) return;
    if (state.timelineDragging) seekTo(timelineTime(event, wrap));
    updateTimelineTip(event, wrap);
  });
  wrap.addEventListener('pointerup', (event) => {
    if (!state.timelineDragging) return;
    state.timelineDragging = false;
    try {
      wrap.releasePointerCapture(event.pointerId);
    } catch {
      /* pointer may already be released */
    }
    if (state.wasPlaying) {
      state.wasPlaying = false;
      startClock();
    }
  });
  wrap.addEventListener('pointercancel', () => {
    state.timelineDragging = false;
    state.wasPlaying = false;
    hideTimelineTip();
  });
  wrap.addEventListener('pointerleave', () => {
    if (!state.timelineDragging) hideTimelineTip();
  });

  $('mode').addEventListener('change', () => {
    updateModeUi();
    applyOptions();
  });
  $('playerSide').addEventListener('change', applyOptions);
  $('showOpponent').addEventListener('change', applyOptions);
  $('hiSpeed').addEventListener('change', applyOptions);
  $('useSkin').addEventListener('change', () => {
    state.viewer.set_skin_enabled($('useSkin').checked);
    state.viewer.advance(state.time);
    drawTimeline();
  });
  $('seed').addEventListener('change', applyOptions);
  $('seed').addEventListener('keydown', (event) => {
    if (event.key === 'Enter') {
      event.preventDefault();
      applyOptions();
      $('seed').blur();
    }
  });
  $('reroll').addEventListener('click', () => {
    const [seed] = crypto.getRandomValues(new Uint32Array(1));
    $('seed').value = '0x' + seed.toString(16).padStart(8, '0');
    applyOptions();
  });

  $('search').addEventListener('input', () => {
    state.filters.query = $('search').value;
    scheduleRender();
  });
  $('versionFilter').addEventListener('change', () => {
    state.filters.version = $('versionFilter').value;
    scheduleRender();
  });
  $('diffFilter').addEventListener('change', () => {
    state.filters.diff = $('diffFilter').value;
    scheduleRender();
  });
  $('sort').addEventListener('change', () => {
    state.filters.sort = $('sort').value;
    scheduleRender();
  });
  $('resetFilters').addEventListener('click', () => {
    $('search').value = '';
    $('versionFilter').value = '';
    $('diffFilter').value = '';
    $('sort').value = 'title';
    state.filters = { query: '', version: '', diff: '', sort: 'title' };
    scheduleRender();
  });

  $('songList').addEventListener('click', (event) => {
    const row = event.target.closest('.song');
    if (!row) return;
    const song = findSong(row.dataset.song);
    if (!song) return;
    const chip = event.target.closest('[data-diff]');
    loadSong(song, chip ? chip.dataset.diff : preferredDiff(song));
  });
  $('songList').addEventListener('keydown', (event) => {
    if (event.key !== 'Enter' && event.key !== ' ') return;
    const row = event.target.closest('.song');
    if (!row) return;
    event.preventDefault();
    const song = findSong(row.dataset.song);
    if (song) loadSong(song, preferredDiff(song));
  });

  $('settingsToggle').addEventListener('click', () => setSettingsOpen(!state.settingsOpen));
  $('settingsClose').addEventListener('click', () => setSettingsOpen(false));
  $('libraryToggle').addEventListener('click', toggleLibrary);
  document.addEventListener('pointerdown', (event) => {
    if (state.settingsOpen && !event.target.closest('#settings')) setSettingsOpen(false);
  });

  $('useSongAudio').addEventListener('change', () => {
    state.useSongAudio = $('useSongAudio').checked;
    if (!state.useSongAudio && state.audioKind === 'song') clearAudio();
    if (state.useSongAudio) {
      const song = state.selection ? findSong(state.selection.id) : null;
      if (song) loadSongAudio(song);
    }
  });
  $('useSfx').addEventListener('change', () => {
    state.useSfx = $('useSfx').checked;
    if (state.useSfx) ensureSfxLoaded();
  });
  $('sfxSet').addEventListener('change', () => {
    state.sfxSet = $('sfxSet').value;
    state.sfxBuffers = new Map();
    loadSfxSet(state.sfxSet);
  });

  $('audioFile').addEventListener('change', () => {
    const file = $('audioFile').files?.[0];
    if (file) loadAudioFile(file);
  });
  $('clearAudio').addEventListener('click', () => {
    clearAudio();
    $('audioFile').value = '';
    setStatus('已移除音频，使用墙钟');
  });
  $('audioOffset').addEventListener('change', () => {
    state.audioOffset = (Number($('audioOffset').value) || 0) / 1000;
    if (state.audioBuffer) {
      if (state.playing) startAudioAt(state.time);
      else stopAudioSource();
    }
  });

  $('runToEnd').addEventListener('click', runToEnd);

  window.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') {
      setSettingsOpen(false);
      return;
    }
    const tag = event.target?.tagName;
    if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return;
    if (event.code === 'Space') {
      event.preventDefault();
      if (state.playing) stopClock();
      else startClock();
    } else if (event.key === 'ArrowLeft') {
      event.preventDefault();
      seekBy(event.shiftKey ? -1 / 60 : -2);
    } else if (event.key === 'ArrowRight') {
      event.preventDefault();
      seekBy(event.shiftKey ? 1 / 60 : 2);
    } else if (event.key === 'Home') {
      event.preventDefault();
      seekTo(state.first);
    } else if (event.key.toLowerCase() === 'r') {
      seekTo(state.first);
    }
  });

  document.addEventListener('visibilitychange', () => {
    if (!document.hidden) state.lastNow = performance.now();
  });

  let dragDepth = 0;
  const hasFiles = (event) => [...(event.dataTransfer?.types ?? [])].includes('Files');
  window.addEventListener('dragenter', (event) => {
    if (!hasFiles(event)) return;
    event.preventDefault();
    dragDepth += 1;
    $('dragOverlay').classList.remove('hidden');
  });
  window.addEventListener('dragover', (event) => {
    if (hasFiles(event)) event.preventDefault();
  });
  window.addEventListener('dragleave', () => {
    dragDepth -= 1;
    if (dragDepth <= 0) {
      dragDepth = 0;
      $('dragOverlay').classList.add('hidden');
    }
  });
  window.addEventListener('drop', async (event) => {
    event.preventDefault();
    dragDepth = 0;
    $('dragOverlay').classList.add('hidden');
    const files = [...(event.dataTransfer?.files ?? [])];
    const audio = files.find(
      (file) => file.type.startsWith('audio/') || /\.(wav|ogg|mp3|flac|m4a|aac)$/i.test(file.name),
    );
    const json = files.find((file) => file.name.toLowerCase().endsWith('.json'));
    if (audio) loadAudioFile(audio);
    if (json) {
      try {
        state.trackMeta = null;
        state.selection = null;
        markSelection();
        await loadChartText(await json.text(), json.name);
      } catch {
        /* status line already updated */
      }
    }
  });
}

async function runToEnd() {
  if (!state.loaded || state.loaded.options.mode === 'preview') return;
  stopClock();
  setStatus('运行到结尾…');
  await nextFrame();
  try {
    const result = JSON.parse(state.viewer.run_to_end());
    state.time = result.time;
    state.eventCursor = null;
    state.lastNow = performance.now();
    updateHud();
    drawTimeline();
    setStatus(`hash ${result.hash} · frame ${result.frame} · events ${result.events}`);
  } catch (error) {
    setStatus('运行失败：' + errorText(error), true, true);
  }
}

// ---------------------------------------------------------------- helpers

function updateUrl(songId, diff) {
  try {
    const url = new URL(window.location.href);
    url.searchParams.set('song', songId);
    url.searchParams.set('diff', diff);
    url.searchParams.delete('chart');
    window.history.replaceState(null, '', url);
  } catch {
    /* file:// or a sandboxed document */
  }
}

function cssEscape(value) {
  return window.CSS?.escape ? CSS.escape(value) : String(value).replace(/["\\]/g, '\\$&');
}

let statusTimer = 0;
function setStatus(text, error = false, hold = false) {
  const box = $('status');
  state.lastStatus = text ?? '';
  window.clearTimeout(statusTimer);
  if (!text) {
    box.classList.add('hidden');
    return;
  }
  box.textContent = text;
  box.classList.remove('hidden');
  box.classList.toggle('error', error);
  statusTimer = window.setTimeout(() => box.classList.add('hidden'), hold ? 8000 : 3200);
}

function errorText(error) {
  const text = typeof error === 'string' ? error : error?.message ?? String(error);
  return text.split('\n')[0];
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
