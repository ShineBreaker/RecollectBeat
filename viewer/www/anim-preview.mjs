// Browser inspector for exported AFP scenes.
//
// The page intentionally has no gameplay bindings: one exported .anim.json can
// be inspected scene by scene, and two independently compiled scenes can be
// stepped together for pixel-level comparison. All parsing, timeline stepping
// and GPU drawing still happen in the shared Rust/wasm renderer.

import init, { create_viewer } from './pkg/rbviewer.js';
import { SkinCatalog } from './skin.mjs';

const WIDTH = 768;
const HEIGHT = 1360;
const catalog = new SkinCatalog();
const $ = (id) => document.getElementById(id);

const state = {
  viewerA: null,
  viewerB: null,
  archives: [],
  packageJson: null,
  package: null,
  archive: null,
  localTextures: new Map(),
  referenceFrames: new Map(),
  referenceCache: new Map(),
  referenceUrl: null,
  referenceShown: null,
  scenes: [],
  infoA: null,
  infoB: null,
  frameCount: 0,
  tick: 0,
  playing: false,
  raf: 0,
  playbackStart: 0,
  playbackTick: 0,
  scanning: false,
  diffToken: 0,
};

function status(text, error = false) {
  const node = $('sourceStatus');
  node.textContent = text;
  node.classList.toggle('danger', error);
  if (error) console.error(text);
}

function parseJson(value) {
  return typeof value === 'string' ? JSON.parse(value) : value;
}

function sceneName(select) {
  return select.value || null;
}

function sceneLabel(scene) {
  return `${scene.name} · ${scene.frames?.length ?? 0}f · ${scene.width}×${scene.height}`;
}

function fillSceneSelects(scenes) {
  for (const id of ['sceneA', 'sceneB']) {
    const select = $(id);
    select.replaceChildren();
    for (const scene of scenes) {
      const option = document.createElement('option');
      option.value = scene.name;
      option.textContent = sceneLabel(scene);
      select.append(option);
    }
  }
}

async function refreshArchives() {
  state.archives = await catalog.animationArchives();
  const select = $('archive');
  select.replaceChildren();
  for (const archive of state.archives) {
    const option = document.createElement('option');
    option.value = archive;
    option.textContent = archive;
    select.append(option);
  }
  if (!state.archives.length) {
    status('没有找到动画归档；可打开本地 .anim.json', true);
    return;
  }
  await selectArchive(state.archives[0], false);
}

async function selectArchive(archive, load = true) {
  if (!archive) return;
  state.archive = archive;
  state.localTextures.clear();
  $('textureFiles').value = '';
  $('archive').value = archive;
  status(`读取 ${archive}.anim.json …`);
  const json = await catalog.animationScene(archive);
  state.packageJson = json;
  state.package = JSON.parse(json);
  state.scenes = state.package.scenes ?? [];
  if (!state.scenes.length) throw new Error(`${archive}: 没有 scene`);
  fillSceneSelects(state.scenes);
  $('sceneA').value = state.scenes[0].name;
  $('sceneB').value = state.scenes[0].name;
  status(`${archive}: ${state.scenes.length} scenes`);
  if (load) await loadBoth();
}

async function readJsonFile(file) {
  state.packageJson = await file.text();
  state.package = JSON.parse(state.packageJson);
  state.archive = state.package.archive;
  state.scenes = state.package.scenes ?? [];
  if (!state.scenes.length) throw new Error(`${file.name}: 没有 scene`);
  fillSceneSelects(state.scenes);
  $('sceneA').value = state.scenes[0].name;
  $('sceneB').value = state.scenes[0].name;
  status(`${file.name}: ${state.scenes.length} scenes，需选择纹理 PNG`);
}

function rememberTextures(files) {
  for (const file of files) {
    state.localTextures.set(file.name.replace(/\.png$/i, ''), file);
  }
  status(`已选择 ${state.localTextures.size} 张本地纹理`);
}

function referenceFrameNumber(name) {
  const matches = [...name.matchAll(/(\d+)/g)];
  return matches.length ? Number(matches.at(-1)[1]) : null;
}

function rememberReferences(files) {
  state.referenceFrames.clear();
  state.referenceCache.clear();
  let next = 0;
  for (const file of files) {
    const frame = referenceFrameNumber(file.name);
    state.referenceFrames.set(frame ?? next++, file);
  }
  status(`参考序列：${state.referenceFrames.size} 帧`);
  updateReferencePane();
  scheduleDiff();
}

async function decodeReference(file) {
  const bitmap = await createImageBitmap(file);
  const canvas = document.createElement('canvas');
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  const context = canvas.getContext('2d', { willReadFrequently: true });
  if (!context) throw new Error('2D reference decoder unavailable');
  context.fillStyle = '#000';
  context.fillRect(0, 0, WIDTH, HEIGHT);
  context.drawImage(bitmap, 0, 0, WIDTH, HEIGHT);
  bitmap.close?.();
  return context.getImageData(0, 0, WIDTH, HEIGHT).data;
}

async function referencePixels(tick) {
  const file = state.referenceFrames.get(tick) ?? state.referenceFrames.get(0);
  if (!file) return null;
  if (!state.referenceCache.has(tick)) {
    state.referenceCache.set(tick, await decodeReference(file));
  }
  return state.referenceCache.get(tick);
}

function updateReferencePane() {
  const enabled = $('compareReference').checked;
  const pane = $('canvasB').closest('.pane');
  pane?.classList.toggle('reference', enabled);
  if (!enabled) {
    state.referenceShown = null;
    return;
  }
  const file = state.referenceFrames.get(state.tick) ?? state.referenceFrames.get(0);
  const shown = file ? `${file.name}:${file.size}:${file.lastModified}` : '';
  if (shown === state.referenceShown) return;
  state.referenceShown = shown;
  if (!file) {
    $('referenceB').classList.add('hidden');
    return;
  }
  if (state.referenceUrl) URL.revokeObjectURL(state.referenceUrl);
  state.referenceUrl = URL.createObjectURL(file);
  $('referenceB').src = state.referenceUrl;
  $('referenceB').classList.remove('hidden');
}

async function decodeTexture(blob) {
  const bitmap = await createImageBitmap(blob);
  const canvas = document.createElement('canvas');
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  const context = canvas.getContext('2d', { willReadFrequently: true });
  if (!context) throw new Error('2D texture decoder unavailable');
  context.drawImage(bitmap, 0, 0);
  const data = context.getImageData(0, 0, bitmap.width, bitmap.height).data;
  const bytes = new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  bitmap.close?.();
  return { width: canvas.width, height: canvas.height, bytes };
}

async function loadSlot(slot) {
  const viewer = slot === 'A' ? state.viewerA : state.viewerB;
  const select = slot === 'A' ? $('sceneA') : $('sceneB');
  const name = sceneName(select);
  if (!name) throw new Error('没有选择场景');
  if (!state.packageJson) throw new Error('没有动画 JSON');
  const archive = state.package?.archive ?? state.archive;
  viewer.resize(WIDTH, HEIGHT);
  const textureNames = parseJson(await viewer.preview_load(state.packageJson, name));
  for (const texture of textureNames) {
    const local = state.localTextures.get(texture);
    if (!local) {
      const remote = await catalog.animationTexture(archive, texture);
      if (!remote) throw new Error(`${archive}/${texture}.png 不存在`);
      const image = await decodeTexture(remote);
      viewer.preview_image(texture, image.width, image.height, image.bytes);
    } else {
      const image = await decodeTexture(local);
      viewer.preview_image(texture, image.width, image.height, image.bytes);
    }
  }
  const info = parseJson(await viewer.preview_install($('linear').checked));
  const result = { ...info, archive, name };
  if (slot === 'A') state.infoA = result;
  else state.infoB = result;
  return result;
}

async function loadBoth() {
  if (!state.packageJson) throw new Error('先选择服务端归档或打开 .anim.json');
  stopPlayback();
  $('loadScenes').disabled = true;
  status('编译场景…');
  try {
    await Promise.all([loadSlot('A'), loadSlot('B')]);
    const frames = [state.infoA?.frames, state.infoB?.frames].filter((value) => Number.isFinite(value) && value > 0);
    state.frameCount = frames.length ? Math.min(...frames) : 0;
    state.tick = 0;
    $('tick').max = String(Math.max(0, state.frameCount - 1));
    $('tick').value = '0';
    $('infoA').textContent = state.infoA
      ? `${state.infoA.name} · ${state.infoA.frames}f · ${state.infoA.size[0]}×${state.infoA.size[1]}`
      : '未载入';
    $('infoB').textContent = state.infoB
      ? `${state.infoB.name} · ${state.infoB.frames}f · ${state.infoB.size[0]}×${state.infoB.size[1]}`
      : '未载入';
    drawTick();
    status(`已载入 ${state.infoA?.name ?? '—'} / ${state.infoB?.name ?? '—'}`);
    scheduleDiff();
  } finally {
    $('loadScenes').disabled = false;
  }
}

function drawViewer(viewer) {
  if (viewer) viewer.preview_draw(state.tick);
}

function drawTick() {
  if (state.frameCount > 0) state.tick = Math.max(0, Math.min(state.frameCount - 1, state.tick));
  $('tick').value = String(state.tick);
  $('frameLabel').textContent = `${state.tick} / ${Math.max(0, state.frameCount - 1)}`;
  drawViewer(state.viewerA);
  drawViewer(state.viewerB);
  if ($('compareReference').checked) updateReferencePane();
}

function setTick(tick) {
  stopPlayback();
  state.tick = Math.max(0, Math.min(Math.max(0, state.frameCount - 1), Math.trunc(tick)));
  drawTick();
  scheduleDiff();
}

function startPlayback() {
  if (state.playing || state.frameCount <= 1) return;
  state.playing = true;
  state.playbackTick = state.tick;
  state.playbackStart = performance.now();
  $('play').textContent = 'Ⅱ 暂停';
  state.raf = requestAnimationFrame(playLoop);
}

function stopPlayback() {
  state.playing = false;
  if (state.raf) cancelAnimationFrame(state.raf);
  state.raf = 0;
  $('play').textContent = '▶ 播放';
}

function playLoop(now) {
  if (!state.playing) return;
  const elapsed = Math.floor((now - state.playbackStart) * 60 / 1000);
  let next = state.playbackTick + elapsed;
  if (next >= state.frameCount) {
    if ($('loop').checked) {
      state.playbackTick = 0;
      state.playbackStart = now;
      next = 0;
    } else {
      next = state.frameCount - 1;
      stopPlayback();
    }
  }
  if (next !== state.tick) {
    state.tick = next;
    drawTick();
    scheduleDiff();
  }
  if (state.playing) state.raf = requestAnimationFrame(playLoop);
}

function nextPaint() {
  return new Promise((resolve) => requestAnimationFrame(() => resolve()));
}

async function captureCanvas(canvas) {
  const off = typeof OffscreenCanvas === 'function'
    ? new OffscreenCanvas(canvas.width, canvas.height)
    : Object.assign(document.createElement('canvas'), { width: canvas.width, height: canvas.height });
  const context = off.getContext('2d', { willReadFrequently: true });
  if (!context) throw new Error('2D capture context unavailable');
  context.drawImage(canvas, 0, 0);
  return context.getImageData(0, 0, canvas.width, canvas.height).data;
}

function diffPixels(a, b) {
  const total = Math.min(a.length, b.length) / 4;
  let sum = 0;
  let changed = 0;
  let max = 0;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -1;
  let maxY = -1;
  const width = WIDTH;
  for (let index = 0; index < total; index++) {
    const p = index * 4;
    const dr = Math.abs(a[p] - b[p]);
    const dg = Math.abs(a[p + 1] - b[p + 1]);
    const db = Math.abs(a[p + 2] - b[p + 2]);
    const pixelMax = Math.max(dr, dg, db);
    sum += dr + dg + db;
    if (pixelMax > 8) {
      changed++;
      const x = index % width;
      const y = Math.floor(index / width);
      minX = Math.min(minX, x);
      minY = Math.min(minY, y);
      maxX = Math.max(maxX, x);
      maxY = Math.max(maxY, y);
    }
    max = Math.max(max, pixelMax);
  }
  return {
    mean: sum / (total * 3 || 1),
    changed,
    ratio: changed / (total || 1),
    max,
    bbox: changed ? [minX, minY, maxX, maxY] : null,
  };
}

function formatDiff(diff) {
  return {
    mean: diff.mean.toFixed(3),
    changed: diff.changed.toLocaleString(),
    ratio: `${(diff.ratio * 100).toFixed(3)}%`,
    max: String(diff.max),
    bbox: diff.bbox ? diff.bbox.join(',') : '—',
  };
}

function showDiff(diff) {
  const text = formatDiff(diff);
  $('meanDiff').textContent = text.mean;
  $('changedPixels').textContent = text.changed;
  $('changedRatio').textContent = text.ratio;
  $('maxDiff').textContent = text.max;
  $('bbox').textContent = text.bbox;
  $('diffSummary').textContent = `第 ${state.tick} 帧`;
}

async function currentDiff() {
  if (!state.infoA || (!state.infoB && !$('compareReference').checked)) return null;
  await nextPaint();
  const a = await captureCanvas($('canvasA'));
  let b;
  if ($('compareReference').checked) {
    b = await referencePixels(state.tick);
    if (!b) {
      status(`参考序列没有第 ${state.tick} 帧`, true);
      return null;
    }
  } else {
    b = await captureCanvas($('canvasB'));
  }
  return diffPixels(a, b);
}

function scheduleDiff() {
  if (state.scanning || !state.infoA || !state.infoB || state.playing) return;
  const token = ++state.diffToken;
  setTimeout(async () => {
    if (token !== state.diffToken) return;
    try {
      const diff = await currentDiff();
      if (diff && token === state.diffToken) showDiff(diff);
    } catch (error) {
      status(`差值失败：${error.message ?? error}`, true);
    }
  }, 80);
}

function appendScanRow(tick, diff) {
  const text = formatDiff(diff);
  const row = document.createElement('tr');
  for (const value of [tick, text.mean, text.changed, text.ratio, text.max, text.bbox]) {
    const cell = document.createElement('td');
    cell.textContent = value;
    row.append(cell);
  }
  $('scanBody').append(row);
}

async function scanFrames() {
  if (state.scanning || !state.infoA || !state.infoB || state.frameCount <= 0) return;
  stopPlayback();
  state.scanning = true;
  $('scan').disabled = true;
  $('scanBody').replaceChildren();
  $('scanStatus').textContent = '扫描中…';
  try {
    for (let tick = 0; tick < state.frameCount; tick++) {
      state.tick = tick;
      drawTick();
      const diff = await currentDiff();
      appendScanRow(tick, diff);
      if (tick % 10 === 0 || tick === state.frameCount - 1) {
        $('scanStatus').textContent = `${tick + 1} / ${state.frameCount}`;
        await nextPaint();
      }
    }
    $('scanStatus').textContent = `完成：${state.frameCount} 帧`;
  } finally {
    state.scanning = false;
    $('scan').disabled = false;
  }
}

function bindUi() {
  $('refreshArchives').addEventListener('click', () => refreshArchives().catch((error) => status(error.message, true)));
  $('archive').addEventListener('change', () => selectArchive($('archive').value).catch((error) => status(error.message, true)));
  $('syncScene').addEventListener('click', () => {
    $('sceneB').value = $('sceneA').value;
  });
  $('loadScenes').addEventListener('click', () => loadBoth().catch((error) => status(error.message, true)));
  $('jsonFile').addEventListener('change', async (event) => {
    const file = event.target.files?.[0];
    if (!file) return;
    try {
      await readJsonFile(file);
    } catch (error) {
      status(`JSON 读取失败：${error.message}`, true);
    }
  });
  $('textureFiles').addEventListener('change', (event) => rememberTextures(event.target.files ?? []));
  $('referenceFiles').addEventListener('change', (event) => rememberReferences(event.target.files ?? []));
  $('compareReference').addEventListener('change', () => {
    updateReferencePane();
    scheduleDiff();
  });
  $('play').addEventListener('click', () => (state.playing ? stopPlayback() : startPlayback()));
  $('prev').addEventListener('click', () => setTick(state.tick - 1));
  $('next').addEventListener('click', () => setTick(state.tick + 1));
  $('restart').addEventListener('click', () => setTick(0));
  $('tick').addEventListener('input', (event) => setTick(Number(event.target.value)));
  $('scan').addEventListener('click', () => scanFrames().catch((error) => status(`扫描失败：${error.message}`, true)));
  document.addEventListener('keydown', (event) => {
    if (event.target instanceof HTMLInputElement || event.target instanceof HTMLSelectElement) return;
    if (event.key === ' ') {
      event.preventDefault();
      state.playing ? stopPlayback() : startPlayback();
    } else if (event.key === 'ArrowLeft') {
      event.preventDefault();
      setTick(state.tick - 1);
    } else if (event.key === 'ArrowRight') {
      event.preventDefault();
      setTick(state.tick + 1);
    }
  });
}

async function main() {
  try {
    await init();
    // wgpu's WebGL2 surface normally clears its drawing buffer after present.
    // Request a preserved context before the surface is created so the
    // inspector can snapshot frames with drawImage for its diff table.
    $('canvasA').getContext('webgl2', { preserveDrawingBuffer: true, antialias: false });
    $('canvasB').getContext('webgl2', { preserveDrawingBuffer: true, antialias: false });
    state.viewerA = await create_viewer($('canvasA'));
    state.viewerB = await create_viewer($('canvasB'));
    state.viewerA.resize(WIDTH, HEIGHT);
    state.viewerB.resize(WIDTH, HEIGHT);
    $('backend').textContent = state.viewerA.backend();
    bindUi();
    await refreshArchives();
    window.__rbAnim = {
      ready: true,
      state: () => ({
        archive: state.archive,
        scenes: state.scenes.map((scene) => scene.name),
        sceneA: sceneName($('sceneA')),
        sceneB: sceneName($('sceneB')),
        tick: state.tick,
        frames: state.frameCount,
        infoA: state.infoA,
        infoB: state.infoB,
      }),
      async loadServer(archive, a, b = a) {
        await selectArchive(archive, false);
        $('sceneA').value = a;
        $('sceneB').value = b;
        await loadBoth();
        return this.state();
      },
      async loadPackage(json, a, b = a) {
        state.packageJson = json;
        state.package = JSON.parse(json);
        state.archive = state.package.archive;
        state.scenes = state.package.scenes ?? [];
        fillSceneSelects(state.scenes);
        $('sceneA').value = a;
        $('sceneB').value = b;
        await loadBoth();
        return this.state();
      },
      setTextures(names) {
        state.localTextures.clear();
        for (const [name, file] of Object.entries(names ?? {})) state.localTextures.set(name, file);
      },
      setTick(tick) {
        setTick(tick);
        return this.state();
      },
      async diff() {
        return currentDiff();
      },
      async scan() {
        await scanFrames();
        return [...$('scanBody').children].length;
      },
      async capture(slot) {
        return Array.from(await captureCanvas(slot === 'B' ? $('canvasB') : $('canvasA')));
      },
      async sample(slot, x, y) {
        const data = await captureCanvas(slot === 'B' ? $('canvasB') : $('canvasA'));
        const offset = (Math.max(0, Math.min(HEIGHT - 1, y)) * WIDTH
          + Math.max(0, Math.min(WIDTH - 1, x))) * 4;
        return Array.from(data.slice(offset, offset + 4));
      },
      async useCanvasReference(slot, frame = 0, name = `frame_${String(frame).padStart(4, '0')}.png`) {
        const canvas = slot === 'B' ? $('canvasB') : $('canvasA');
        const blob = await new Promise((resolve, reject) => canvas.toBlob(
          (value) => value ? resolve(value) : reject(new Error('canvas PNG capture failed')),
          'image/png',
        ));
        state.referenceFrames.clear();
        state.referenceCache.clear();
        state.referenceFrames.set(frame, new File([blob], name, { type: 'image/png' }));
        $('compareReference').checked = true;
        updateReferencePane();
        return this.state();
      },
    };
  } catch (error) {
    status(`初始化失败：${error.message ?? error}`, true);
    throw error;
  }
}

main();
