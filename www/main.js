// RecollectBeat Viewer front end.
//
// The Rust/wasm side owns chart parsing, the runtime table, the 60 Hz stepping and the wgpu draw.
// This file owns only the platform clock and the DOM:
//
//   performance.now() or audio.currentTime  ->  viewer.advance(time)
//
// The viewer never counts render frames. Changing the display refresh rate changes how often the
// same time is sampled, not which logic step is reached.

import init, { create_viewer } from './pkg/rbviewer.js';

const $ = (id) => document.getElementById(id);

const state = {
  viewer: null,
  loaded: null,
  hud: null,
  chartList: [],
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
  audio: null,
  audioUrl: null,
  audioOk: false,
  audioOffset: 0,
  lastStatus: '',
  skin: null,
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

  new ResizeObserver(sizeCanvas).observe($('stage'));
  sizeCanvas();
  bindUi();
  updateModeUi();
  await loadSkin();
  await initLibrary();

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
      const loaded = await loadChartText(text, name);
      return loaded;
    },
    async loadChartPath(path) {
      return loadChartFromPath(path);
    },
    async setOptions(seedHex, side, opponent, mode) {
      $('seed').value = seedHex;
      $('playerSide').value = String(side);
      $('showOpponent').checked = Boolean(opponent);
      $('mode').value = mode === 'preview' ? 'preview' : 'game';
      await applyOptions();
      return JSON.parse(state.viewer.loaded_json());
    },
    setTime(t) {
      stopClock();
      seekTo(t);
      return JSON.parse(state.viewer.state_json());
    },
    validateCapture(observationsJson, frameOffset = 0) {
      const report = JSON.parse(state.viewer.validate_capture(observationsJson, frameOffset));
      updateHud();
      return report;
    },
    seekTo,
    play: startClock,
    pause: stopClock,
    options: () => (state.loaded ? state.loaded.options : null),
    status: () => state.lastStatus,
    skin: () => state.skin,
  };

  const params = new URLSearchParams(window.location.search);
  if (params.has('chart')) {
    try {
      await loadChartFromPath(params.get('chart'));
      if (params.has('side')) {
        $('playerSide').value = params.get('side') === '1' ? '1' : '0';
        await applyOptions();
      }
      if (params.has('mode') && params.get('mode') === 'preview') {
        $('mode').value = 'preview';
        await applyOptions();
      }
      if (params.has('t')) seekTo(Number(params.get('t')));
      if (params.get('playing') === '1') play();
    } catch (error) {
      setStatus('载入失败：' + errorText(error), true, true);
    }
  }

  requestAnimationFrame(frame);
}

// ---------------------------------------------------------------- canvas / clock

function sizeCanvas() {
  const stage = $('stage');
  const canvas = $('canvas');
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = Math.max(1, Math.round(stage.clientWidth * dpr));
  const h = Math.max(1, Math.round(stage.clientHeight * dpr));
  if (canvas.width === w && canvas.height === h) return;
  canvas.width = w;
  canvas.height = h;
  if (state.viewer) state.viewer.resize(w, h);
}

function frame(now) {
  requestAnimationFrame(frame);
  if (!state.viewer) return;

  if (state.playing) {
    if (state.audio && state.audioOk && !state.audio.paused) {
      state.time = state.audio.currentTime + state.audioOffset;
    } else {
      const last = state.lastNow || now;
      const dt = clamp((now - last) / 1000, 0, 0.25);
      state.time += dt * state.speed;
      state.lastNow = now;
    }
    if (state.time >= state.end) {
      state.time = state.end;
      stopClock();
    } else if (state.time < state.first) {
      state.time = state.first;
    }
  }

  state.viewer.advance(state.time);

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
  if (state.time >= state.end - 1e-6) seekTo(state.first);
  state.playing = true;
  state.lastNow = performance.now();
  if (state.audio) {
    state.audio.playbackRate = state.speed;
    const target = Math.max(0, state.time - state.audioOffset);
    if (Number.isFinite(target) && Math.abs(state.audio.currentTime - target) > 0.08) {
      try {
        state.audio.currentTime = target;
      } catch {
        /* metadata not ready; play() will start from 0 */
      }
    }
    state.audio
      .play()
      .then(() => {
        state.audioOk = true;
      })
      .catch((error) => {
        state.audioOk = false;
        setStatus('音频无法播放，使用墙钟：' + errorText(error), true);
      });
  }
  updatePlayButton();
}

function stopClock() {
  state.playing = false;
  if (state.audio) state.audio.pause();
  updatePlayButton();
}

function updatePlayButton() {
  $('playPause').textContent = state.playing ? '暂停' : '播放';
}

function seekTo(time) {
  if (!state.loaded) return;
  state.time = clamp(Number.isFinite(time) ? time : state.first, state.first, state.end);
  if (state.audio && state.audio.readyState >= 1) {
    try {
      state.audio.currentTime = Math.max(0, state.time - state.audioOffset);
    } catch {
      /* the element may still be loading */
    }
  }
  state.lastNow = performance.now();
  state.viewer.advance(state.time);
  updateHud();
}

// ---------------------------------------------------------------- chart loading

async function loadChartText(text, name) {
  if (!state.viewer) throw new Error('renderer not ready');
  stopClock();
  setStatus('解析谱面…');
  await nextFrame();
  let loaded;
  try {
    loaded = JSON.parse(state.viewer.set_chart(text, name));
  } catch (error) {
    setStatus('谱面载入失败：' + errorText(error), true, true);
    throw error;
  }
  applyLoaded(loaded);
  setStatus(`已载入 ${name} · ${loaded.info.notes} 个对象`, false);
  return loaded;
}

async function loadChartFromPath(path) {
  const response = await fetch('/api/chart?path=' + encodeURIComponent(path), { cache: 'no-store' });
  if (!response.ok) {
    throw new Error(`HTTP ${response.status}: ${(await response.text()).slice(0, 200)}`);
  }
  const text = await response.text();
  const name = path.split('/').pop() || path;
  const loaded = await loadChartText(text, name);
  const select = $('chartSelect');
  if ([...select.options].some((option) => option.value === path)) select.value = path;
  return loaded;
}

function applyLoaded(loaded, keepTime = false) {
  state.loaded = loaded;
  state.first = loaded.first_time;
  state.end = loaded.end_time;
  if (!keepTime) state.time = loaded.time;
  state.time = clamp(state.time, state.first, state.end);
  state.hud = null;

  $('seek').min = String(state.first);
  $('seek').max = String(state.end);
  $('seek').disabled = false;
  $('playPause').disabled = false;
  $('restart').disabled = false;
  $('empty').classList.add('hidden');

  $('seed').value = loaded.options.seed_hex;
  $('playerSide').value = String(loaded.options.player_side);
  $('showOpponent').checked = loaded.options.show_opponent;
  $('mode').value = loaded.options.mode;

  updateInfo(loaded);
  updateModeUi();
  updateHud();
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
    $('useSkin').disabled = false;
    $('useSkin').checked = true;
    setStatus(`原版贴图已加载：${report.sprites} 个 sprite`);
  } catch (error) {
    console.warn('skin not loaded:', error);
  }
}

async function initLibrary() {
  try {
    const response = await fetch('/api/charts', { cache: 'no-store' });
    if (!response.ok) return;
    const data = await response.json();
    state.chartList = Array.isArray(data.charts) ? data.charts : [];
    if (state.chartList.length === 0) return;
    $('libraryWrap').classList.remove('hidden');
    renderLibrary();
  } catch {
    // Static hosting: the file picker remains the entry point.
  }
}

function renderLibrary() {
  const select = $('chartSelect');
  const filter = $('chartFilter').value.trim().toLowerCase();
  const fragment = document.createDocumentFragment();
  let shown = 0;
  for (const entry of state.chartList) {
    const path = typeof entry === 'string' ? entry : entry.path;
    if (!path) continue;
    if (filter && !path.toLowerCase().includes(filter)) continue;
    const option = document.createElement('option');
    option.value = path;
    option.textContent = path;
    fragment.appendChild(option);
    shown += 1;
  }
  select.replaceChildren(fragment);
  $('libraryCount').textContent = filter
    ? `${shown} / ${state.chartList.length}`
    : `${state.chartList.length} 张`;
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
    mode: $('mode').value === 'preview' ? 'preview' : 'game',
  };
}

async function applyOptions() {
  updateModeUi();
  if (!state.loaded) return;
  let options;
  try {
    options = readOptions();
  } catch (error) {
    setStatus(errorText(error), true);
    return;
  }
  const time = state.time;
  const wasPlaying = state.playing;
  if (wasPlaying) stopClock();
  try {
    const loaded = JSON.parse(
      state.viewer.set_options(options.seed, options.side, options.opponent, options.mode),
    );
    applyLoaded(loaded, true);
    state.time = clamp(time, state.first, state.end);
    state.viewer.advance(state.time);
    updateHud();
    if (wasPlaying) startClock();
  } catch (error) {
    setStatus('选项应用失败：' + errorText(error), true, true);
  }
}

function updateModeUi() {
  const mode = $('mode').value;
  $('showOpponent').disabled = mode === 'preview';
  $('runToEnd').disabled = !state.loaded || mode !== 'game';
  $('modeBadge').textContent = mode;
  $('modeBadge').classList.toggle('accent', mode === 'game');
  $('modeHint').textContent =
    mode === 'game'
      ? '真实 rbsim::Sim，不注入本地触摸：本地对象按原版 MISS 规则消失；对面默认每个对象准时命中。'
      : '仅用于读谱：所有对象按谱面 start 生成，不判定、不消失，双侧同时绘制；不代表游戏规则。';
}

// ---------------------------------------------------------------- HUD

function updateHud() {
  if (!state.viewer || !state.loaded) return;
  let hud;
  try {
    hud = JSON.parse(state.viewer.state_json());
  } catch {
    return;
  }
  state.hud = hud;
  if (!hud.loaded) return;

  if (!state.seeking) $('seek').value = String(state.time);
  $('timeLabel').textContent = formatTime(state.time);
  $('hudTime').textContent = formatTime(state.time);
  $('frameLabel').textContent = `frame ${hud.frame}`;
  const bpm = Number.isFinite(hud.bpm) ? hud.bpm.toFixed(2) : '—';
  $('hudSub').textContent = `frame ${hud.frame} · BPM ${bpm} · ${state.playing ? 'playing' : 'paused'}`;
  $('bpmLabel').textContent = `BPM ${bpm}`;
  const local = hud.visible?.local ?? 0;
  const opponent = hud.visible?.opponent ?? 0;
  $('visibleLabel').textContent = `可见 ${local + opponent}（本地 ${local} / 对面 ${opponent}）`;
  $('hudNotes').textContent = `visible ${local + opponent}`;
  $('hash').textContent = hud.hash || '—';
  $('events').textContent = hud.game ? String(hud.game.events) : '—';
  $('modeBadge').textContent = hud.options.mode;
}

function formatTime(time) {
  const negative = time < 0;
  let ms = Math.round(Math.abs(time) * 1000);
  const minutes = Math.floor(ms / 60000);
  ms -= minutes * 60000;
  const seconds = Math.floor(ms / 1000);
  const millis = ms % 1000;
  return `${negative ? '-' : ''}${String(minutes).padStart(2, '0')}:${String(seconds).padStart(
    2,
    '0',
  )}.${String(millis).padStart(3, '0')}`;
}

// ---------------------------------------------------------------- audio

function loadAudioFile(file) {
  clearAudio();
  const url = URL.createObjectURL(file);
  const audio = new Audio(url);
  audio.preload = 'auto';
  audio.playbackRate = state.speed;
  audio.addEventListener('ended', () => {
    if (state.playing) {
      state.time = Math.min(state.time, state.end);
      stopClock();
    }
  });
  audio.addEventListener('error', () => setStatus('音频解码失败', true));
  state.audio = audio;
  state.audioUrl = url;
  state.audioOk = true;
  setStatus(`音频：${file.name}（使用音频时钟）`);
}

function clearAudio() {
  if (state.audio) {
    state.audio.pause();
    state.audio.removeAttribute('src');
    state.audio.load();
  }
  if (state.audioUrl) URL.revokeObjectURL(state.audioUrl);
  state.audio = null;
  state.audioUrl = null;
  state.audioOk = false;
}

// ---------------------------------------------------------------- UI wiring

function bindUi() {
  $('openChart').addEventListener('click', () => $('chartFile').click());
  $('chartFile').addEventListener('change', async () => {
    const file = $('chartFile').files?.[0];
    if (!file) return;
    try {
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
  $('speed').addEventListener('change', () => {
    state.speed = Number($('speed').value) || 1;
    if (state.audio) state.audio.playbackRate = state.speed;
    state.lastNow = performance.now();
  });

  const seek = $('seek');
  seek.addEventListener('pointerdown', () => {
    if (!state.loaded) return;
    state.seeking = true;
    state.wasPlaying = state.playing;
    if (state.playing) stopClock();
  });
  seek.addEventListener('input', () => {
    if (!state.loaded) return;
    state.time = clamp(Number(seek.value), state.first, state.end);
    state.viewer.advance(state.time);
    updateHud();
  });
  const finishSeek = () => {
    if (!state.seeking) return;
    state.seeking = false;
    if (state.wasPlaying) {
      state.wasPlaying = false;
      startClock();
    }
  };
  seek.addEventListener('pointerup', finishSeek);
  seek.addEventListener('pointercancel', finishSeek);

  $('mode').addEventListener('change', () => {
    updateModeUi();
    applyOptions();
  });
  $('playerSide').addEventListener('change', applyOptions);
  $('showOpponent').addEventListener('change', applyOptions);
  $('useSkin').addEventListener('change', () => {
    state.viewer.set_skin_enabled($('useSkin').checked);
    state.viewer.advance(state.time);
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

  $('chartFilter').addEventListener('input', renderLibrary);
  $('chartSelect').addEventListener('change', () => {
    const path = $('chartSelect').value;
    if (path) loadChartFromPath(path).catch((error) => setStatus('载入失败：' + errorText(error), true, true));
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
    if (state.audio && state.audio.readyState >= 1) {
      try {
        state.audio.currentTime = Math.max(0, state.time - state.audioOffset);
      } catch {
        /* ignore */
      }
    }
  });

  $('runToEnd').addEventListener('click', runToEnd);

  window.addEventListener('keydown', (event) => {
    const tag = event.target?.tagName;
    if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return;
    if (event.code === 'Space') {
      event.preventDefault();
      if (state.playing) stopClock();
      else startClock();
    } else if (event.key === 'ArrowLeft') {
      event.preventDefault();
      seekTo(state.time - (event.shiftKey ? 1 / 60 : 2));
    } else if (event.key === 'ArrowRight') {
      event.preventDefault();
      seekTo(state.time + (event.shiftKey ? 1 / 60 : 2));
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
        await loadChartText(await json.text(), json.name);
      } catch {
        /* status line already updated */
      }
    }
  });
}

async function runToEnd() {
  if (!state.loaded || state.loaded.options.mode !== 'game') return;
  stopClock();
  setStatus('运行到结尾…');
  await nextFrame();
  try {
    const result = JSON.parse(state.viewer.run_to_end());
    state.time = result.time;
    state.lastNow = performance.now();
    updateHud();
    setStatus(`hash ${result.hash} · frame ${result.frame} · events ${result.events}`);
  } catch (error) {
    setStatus('运行失败：' + errorText(error), true, true);
  }
}

// ---------------------------------------------------------------- helpers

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
