// End-to-end smoke test: serve the built viewer, drive headless Chromium over CDP, and verify
// that the wasm build plays the synthetic chart and produces the same judgement hash as the
// native helper.
//
// No npm dependencies: Node 26 has fetch and WebSocket. Chromium must support WebGL2; the test
// launches it with SwiftShader so it also works on machines without a GPU.
//
//   scripts/build.sh
//   node tests/browser.mjs
//
// The screenshot is written to tests/output/browser.png (gitignored).

import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const OUT = path.join(ROOT, 'tests', 'output');
const CHROMIUM = process.env.CHROMIUM || 'chromium';
const PINNED = JSON.parse(
  fs.readFileSync(path.join(ROOT, 'tests', 'fixtures', 'synthetic.game-hash.txt'), 'utf8'),
);
const PINNED_HISPEED2 = JSON.parse(
  fs.readFileSync(path.join(ROOT, 'tests', 'fixtures', 'synthetic.game-hash-hispeed2.txt'), 'utf8'),
);

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function requireBuild() {
  const wasm = path.join(ROOT, 'www', 'pkg', 'rbviewer_bg.wasm');
  if (!fs.existsSync(wasm)) {
    throw new Error(`missing ${wasm}; run scripts/build.sh first`);
  }
}

async function startServer(chartsDir, skinDir, libraryDir) {
  const args = [
    '-I',
    'scripts/serve.py',
    '--root',
    'www',
    '--charts',
    chartsDir,
    '--port',
    '0',
  ];
  // serve.py defaults to RB_DATA_DIR/skin.  The browser test needs an explicit
  // empty value when RB_SKIN_DIR is unset so that its geometry fallback check
  // remains independent of the developer data root.
  args.push('--skin', skinDir ?? '');
  if (libraryDir) args.push('--library', libraryDir);
  const child = spawn('python3', args, {
    cwd: ROOT,
    stdio: ['ignore', 'ignore', 'pipe'],
  });
  const port = await new Promise((resolve, reject) => {
    let buffer = '';
    const timer = setTimeout(() => reject(new Error('dev server did not start')), 10000);
    child.stderr.on('data', (chunk) => {
      buffer += chunk.toString();
      const match = buffer.match(/viewer: http:\/\/127\.0\.0\.1:(\d+)\//);
      if (match) {
        clearTimeout(timer);
        resolve(Number(match[1]));
      }
    });
    child.on('exit', (code) => {
      clearTimeout(timer);
      reject(new Error(`dev server exited with ${code}: ${buffer}`));
    });
  });
  return { child, port };
}

async function startChrome(profile) {
  const child = spawn(
    CHROMIUM,
    [
      '--headless=new',
      '--no-sandbox',
      '--disable-dev-shm-usage',
      '--use-gl=angle',
      // SwiftShader is the GPU-less default; some drivers return a null WebGL2 context for it,
      // so RB_ANGLE can select another ANGLE backend (for example `gl`) on those machines.
      `--use-angle=${process.env.RB_ANGLE || 'swiftshader'}`,
      '--enable-unsafe-swiftshader',
      '--remote-debugging-port=0',
      `--user-data-dir=${profile}`,
      '--window-size=1400,1000',
      '--hide-scrollbars',
      'about:blank',
    ],
    { stdio: ['ignore', 'ignore', 'pipe'] },
  );
  const activePort = path.join(profile, 'DevToolsActivePort');
  let stderr = '';
  child.stderr.on('data', (chunk) => {
    stderr += chunk.toString();
  });
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline) {
    if (fs.existsSync(activePort)) {
      const lines = fs.readFileSync(activePort, 'utf8').trim().split('\n');
      if (lines.length >= 2) {
        const wsUrl = `ws://127.0.0.1:${lines[0]}${lines[1]}`;
        return { child, wsUrl };
      }
    }
    if (child.exitCode !== null) break;
    await sleep(100);
  }
  child.kill('SIGTERM');
  throw new Error('Chromium did not expose a DevTools endpoint:\n' + stderr.slice(-2000));
}

class Cdp {
  constructor(url) {
    this.ws = new WebSocket(url);
    this.nextId = 1;
    this.pending = new Map();
    this.events = [];
    this.ws.addEventListener('message', (event) => {
      const message = JSON.parse(event.data);
      if (message.id) {
        const pending = this.pending.get(message.id);
        if (!pending) return;
        this.pending.delete(message.id);
        if (message.error) pending.reject(new Error(`${pending.method}: ${message.error.message}`));
        else pending.resolve(message.result);
      } else {
        this.events.push(message);
      }
    });
    this.ws.addEventListener('close', () => {
      for (const pending of this.pending.values()) {
        pending.reject(new Error('CDP socket closed'));
      }
      this.pending.clear();
    });
  }

  async open() {
    if (this.ws.readyState === WebSocket.OPEN) return;
    await new Promise((resolve, reject) => {
      this.ws.addEventListener('open', resolve, { once: true });
      this.ws.addEventListener('error', reject, { once: true });
    });
  }

  send(method, params = {}, sessionId) {
    const id = this.nextId++;
    const payload = { id, method, params };
    if (sessionId) payload.sessionId = sessionId;
    const promise = new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject, method });
    });
    this.ws.send(JSON.stringify(payload));
    return promise;
  }

  close() {
    this.ws.close();
  }
}

async function evaluate(cdp, sessionId, expression) {
  const result = await cdp.send(
    'Runtime.evaluate',
    {
      expression,
      returnByValue: true,
      awaitPromise: true,
      userGesture: true,
    },
    sessionId,
  );
  if (result.exceptionDetails) {
    const detail =
      result.exceptionDetails.exception?.description ||
      result.exceptionDetails.exception?.value ||
      result.exceptionDetails.text;
    throw new Error(`page exception: ${detail}`);
  }
  return result.result?.value;
}

async function waitFor(cdp, sessionId, expression, timeout = 30000) {
  const deadline = Date.now() + timeout;
  let lastError = '';
  while (Date.now() < deadline) {
    try {
      const value = await evaluate(cdp, sessionId, expression);
      if (value) return value;
    } catch (error) {
      lastError = String(error);
    }
    await sleep(100);
  }
  throw new Error(`timeout waiting for ${expression}${lastError ? `\n${lastError}` : ''}`);
}

/// Read the run4 arcade capture from the RecollectBeat fixture directory into the ReflecBeat
/// browser-test chart directory. Returns null when the fixture is not configured.
function loadArcadeFixture(chartsDir) {
  const dir = process.env.RB_FIXTURE_DIR;
  if (!dir) return null;
  const songs = fs.readFileSync(path.join(dir, 'songs.tsv'), 'utf8').trim().split('\n');
  const header = songs[0].split('\t');
  const row = songs.find((line) => line.startsWith('run4\t'));
  if (!row) throw new Error('run4 row missing from songs.tsv');
  const cells = row.split('\t');
  const field = (name) => cells[header.indexOf(name)];
  const chart = field('chart') + '.json';
  fs.copyFileSync(path.join(dir, chart), path.join(chartsDir, chart));

  const lines = fs
    .readFileSync(path.join(dir, 'obs-run4.tsv'), 'utf8')
    .trim()
    .split('\n');
  const obsHeader = lines[0].split('\t');
  const index = (name) => obsHeader.indexOf(name);
  const columns = ['frame', 'idx', 'x', 'y', 'c0m', 'counter', 'judged19c'].map(index);
  const rows = lines.slice(1).map((line) => {
    const cells = line.split('\t');
    return columns.map((column, i) => (i === 6 ? Number(cells[column] !== '0') : Number(cells[column])));
  });
  return {
    chart,
    seed: field('seed'),
    side: Number(field('player_side')),
    rows,
    obsJson: JSON.stringify(rows),
  };
}

/// Read the run1a float-position capture (uncapped; route-level comparison only). The rows are
/// written as a JSON file next to the chart and fetched by the page, so the CDP expression stays
/// small. Returns null when the fixture or the run1a export is absent.
function loadRouteFixture(chartsDir) {
  const dir = process.env.RB_FIXTURE_DIR;
  if (!dir) return null;
  if (!fs.existsSync(path.join(dir, 'obs-run1a.tsv'))) return null;
  const songs = fs.readFileSync(path.join(dir, 'songs.tsv'), 'utf8').trim().split('\n');
  const header = songs[0].split('\t');
  const row = songs.find((line) => line.startsWith('run1a\t'));
  if (!row) throw new Error('run1a row missing from songs.tsv');
  const cells = row.split('\t');
  const field = (name) => cells[header.indexOf(name)];
  const chart = field('chart') + '.json';
  fs.copyFileSync(path.join(dir, chart), path.join(chartsDir, chart));

  const lines = fs
    .readFileSync(path.join(dir, 'obs-run1a.tsv'), 'utf8')
    .trim()
    .split('\n');
  const obsHeader = lines[0].split('\t');
  const index = (name) => obsHeader.indexOf(name);
  const columns = ['frame', 'idx', 'ax', 'ay', 'c0m', 'counter', 'judged19c'].map(index);
  const rows = lines.slice(1).map((line) => {
    const cells = line.split('\t');
    return columns.map((column, i) => (i === 6 ? Number(cells[column] !== '0') : Number(cells[column])));
  });
  const obsFile = 'obs-run1a.json';
  fs.writeFileSync(path.join(chartsDir, obsFile), JSON.stringify(rows));
  return {
    chart,
    seed: field('seed'),
    side: Number(field('player_side')),
    rows: rows.length,
    obsFile,
  };
}

/// One-song package fixture: `fumens/Synthetic Preview/{song.json,cover.png,audio.ogg,notes_*}`.
/// The real 667-song library is produced by `scripts/export_library.py`; the browser test uses this
/// fixture so it stays independent of the installed game data. The OGG is generated with ffmpeg
/// when available; audio assertions are skipped otherwise.
function writeTestLibrary() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'rbviewer-library-'));
  const folder = path.join(dir, 'fumens', 'Synthetic Preview');
  fs.mkdirSync(folder, { recursive: true });
  fs.copyFileSync(
    path.join(ROOT, 'tests', 'fixtures', 'synthetic.json'),
    path.join(folder, 'notes_basic.json'),
  );
  fs.copyFileSync(
    path.join(ROOT, 'tests', 'fixtures', 'synthetic.json'),
    path.join(folder, 'notes_hard.json'),
  );
  fs.writeFileSync(
    path.join(folder, 'cover.png'),
    Buffer.from(
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
      'base64',
    ),
  );
  const ogg = path.join(folder, 'audio.ogg');
  const ffmpeg = spawnSync(
    'ffmpeg',
    [
      '-v', 'error', '-y',
      '-f', 'lavfi', '-i', 'anullsrc=r=44100:cl=stereo',
      '-t', '10', '-c:a', 'libvorbis', ogg,
    ],
    { stdio: 'ignore' },
  );
  const hasAudio = ffmpeg.status === 0 && fs.existsSync(ogg);

  fs.mkdirSync(path.join(dir, 'sfx'), { recursive: true });
  const sfxSets = {};
  if (hasAudio) {
    fs.copyFileSync(ogg, path.join(dir, 'sfx', 'test_just.ogg'));
    sfxSets.default1 = {
      just: 'test_just.ogg',
      great: 'test_just.ogg',
      good: 'test_just.ogg',
      long_end: 'test_just.ogg',
      rival: 'test_just.ogg',
    };
  }

  const song = {
    format: 1,
    id: 'synthetic',
    title: 'Synthetic Preview',
    artist: 'rbviewer test',
    version: 6,
    version_name: '悠久のリフレシア',
    levels: { b: 1, h: 9 },
    type4: { b: true, h: true },
    charts: { b: 'notes_basic.json', h: 'notes_hard.json' },
    cover: 'cover.png',
    audio: hasAudio ? 'audio.ogg' : null,
  };
  fs.writeFileSync(path.join(folder, 'song.json'), JSON.stringify(song, null, 2));
  fs.writeFileSync(
    path.join(dir, 'library.json'),
    JSON.stringify({
      schema: 2,
      data_version: 'test',
      fumens: 'fumens',
      songs: [
        {
          id: 'synthetic',
          dir: 'Synthetic Preview',
          music_id: 1,
          title: 'Synthetic Preview',
          artist: 'rbviewer test',
          title_source: 'music_table',
          version: 6,
          version_name: '悠久のリフレシア',
          cover: 'Synthetic Preview/cover.png',
          audio: hasAudio ? 'Synthetic Preview/audio.ogg' : null,
          charts: {
            b: { path: 'Synthetic Preview/notes_basic.json', level: 1, type4: true },
            h: { path: 'Synthetic Preview/notes_hard.json', level: 9, type4: true },
          },
        },
      ],
      sfx: { sets: sfxSets, special: {} },
    }),
  );
  return { dir, hasAudio, hasSfx: hasAudio };
}

async function main() {
  requireBuild();
  fs.mkdirSync(OUT, { recursive: true });
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'rbviewer-chrome-'));
  const chartsDir = fs.mkdtempSync(path.join(os.tmpdir(), 'rbviewer-charts-'));
  fs.copyFileSync(
    path.join(ROOT, 'tests', 'fixtures', 'synthetic.json'),
    path.join(chartsDir, 'synthetic.json'),
  );
  const arcade = loadArcadeFixture(chartsDir);
  const routeArcade = loadRouteFixture(chartsDir);
  const skinDir = process.env.RB_SKIN_DIR ? path.resolve(process.env.RB_SKIN_DIR) : null;
  const testLibrary = writeTestLibrary();
  const libraryDir = testLibrary.dir;
  const { child: server, port } = await startServer(chartsDir, skinDir, libraryDir);
  const { child: chrome, wsUrl } = await startChrome(profile);
  const cdp = new Cdp(wsUrl);
  const results = {};

  try {
    await cdp.open();
    const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    await cdp.send('Page.enable', {}, sessionId);
    await cdp.send('Runtime.enable', {}, sessionId);
    await cdp.send('Log.enable', {}, sessionId);
    await cdp.send(
      'Emulation.setDeviceMetricsOverride',
      { width: 1400, height: 1000, deviceScaleFactor: 1, mobile: false },
      sessionId,
    );

    const base = `http://127.0.0.1:${port}/`;

    // ---- default page: AutoPlay + the full-library surface -------------------------------------
    await cdp.send('Page.navigate', { url: base }, sessionId);
    await waitFor(cdp, sessionId, 'window.__rbViewer && window.__rbViewer.ready');
    const defaultState = await evaluate(cdp, sessionId, 'window.__rbViewer.state()');
    assert.equal(defaultState.options.mode, 'auto', 'the web page defaults to AutoPlay');
    assert.equal(defaultState.options.show_opponent, false, 'the opponent half is hidden by default');

    const library = await evaluate(cdp, sessionId, 'window.__rbViewer.library()');
    assert.equal(library.source, 'arcade');
    assert.equal(library.total, 1);
    assert.equal(library.shown, 1);
    assert.ok(library.root && library.root.includes('rbviewer-library-'));
    assert.equal(library.audio, testLibrary.hasAudio ? 1 : 0);
    assert.equal(library.sfxSets, testLibrary.hasSfx ? 1 : 0);
    const rows = await evaluate(cdp, sessionId, "document.querySelectorAll('#songList .song').length");
    assert.equal(rows, 1);
    const jacket = await evaluate(
      cdp,
      sessionId,
      `(async () => {
        const img = document.querySelector('#songList img.jacket');
        if (!img) return null;
        if (!img.complete) await new Promise((resolve) => img.addEventListener('load', resolve, { once: true }));
        return { w: img.naturalWidth, h: img.naturalHeight };
      })()`,
    );
    assert.deepEqual(jacket, { w: 1, h: 1 }, 'the library serves the jacket PNG');

    const type4Filter = await evaluate(
      cdp,
      sessionId,
      `(async () => {
        const select = document.getElementById('diffFilter');
        select.value = 't4';
        select.dispatchEvent(new Event('change', { bubbles: true }));
        await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        return {
          songs: document.querySelectorAll('#songList .song').length,
          chips: document.querySelectorAll('#songList .lv-type4').length,
          label: document.getElementById('libraryCount').textContent,
        };
      })()`,
    );
    assert.equal(type4Filter.songs, 1);
    assert.equal(type4Filter.chips, 2, 'both synthetic difficulties are marked type 4');
    assert.equal(type4Filter.label, '1 / 1 首');
    await evaluate(
      cdp,
      sessionId,
      `(async () => {
        const select = document.getElementById('diffFilter');
        select.value = '';
        select.dispatchEvent(new Event('change', { bubbles: true }));
        await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      })()`,
    );

    const selected = await evaluate(
      cdp,
      sessionId,
      `window.__rbViewer.loadSong('synthetic', 'h').then((loaded) => ({
        mode: loaded.options.mode,
        notes: loaded.info.notes,
        title: document.getElementById('trackTitle').textContent,
        timeline: window.__rbViewer.timeline(),
      }))`,
    );
    assert.equal(selected.mode, 'auto', 'a library selection keeps AutoPlay');
    assert.equal(selected.notes, 20);
    assert.ok(selected.title.includes('Synthetic Preview'));
    assert.ok(selected.title.includes('HARD'));
    assert.equal(selected.timeline.bins, 480);
    assert.ok(selected.timeline.total >= 20, `timeline objects ${selected.timeline.total}`);
    assert.equal(await evaluate(cdp, sessionId, "document.querySelectorAll('#songList .song.active').length"), 1);

    if (testLibrary.hasAudio) {
      await waitFor(
        cdp,
        sessionId,
        "window.__rbViewer.audio().ok === true && window.__rbViewer.audio().kind === 'song'",
      );
    }
    const audio = await evaluate(cdp, sessionId, 'window.__rbViewer.audio()');
    if (testLibrary.hasAudio) {
      assert.equal(audio.kind, 'song');
      assert.ok(audio.src && audio.src.endsWith('/library/audio/Synthetic%20Preview.ogg'), audio.src);
      assert.equal(audio.useSongAudio, true);
      assert.ok(audio.duration > 0, `decoded audio duration ${audio.duration}`);
    }
    let sfxLoaded = 0;
    let sfxPlayed = 0;
    if (testLibrary.hasSfx) {
      sfxLoaded = await evaluate(cdp, sessionId, "window.__rbViewer.setSfxSet('default1')");
      assert.ok(sfxLoaded >= 4, `decoded sfx buffers ${sfxLoaded}`);
      sfxPlayed = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const song = document.getElementById('useSongAudio');
          song.checked = false;
          song.dispatchEvent(new Event('change', { bubbles: true }));
          window.__rbViewer.seekTo(0.5);
          window.__rbViewer.play();
          let now = performance.now();
          for (let i = 0; i < 8; i += 1) {
            now += 250;
            window.__rbViewer.tick(now);
            await new Promise((resolve) => setTimeout(resolve, 2));
          }
          const played = window.__rbViewer.audio().sfxPlayed;
          window.__rbViewer.pause();
          return played;
        })()`,
      );
      assert.ok(sfxPlayed > 0, `hit sounds played: ${sfxPlayed}`);
    }

    const transport = await evaluate(
      cdp,
      sessionId,
      `(async () => {
        window.__rbViewer.setTime(2.0);
        window.__rbViewer.setSpeed(0.5);
        const ab = window.__rbViewer.setAbLoop(1.0, 2.0);
        const label = document.getElementById('timeLabel').textContent;
        window.__rbViewer.setAbLoop(null, null);
        window.__rbViewer.play();
        await new Promise((resolve) => setTimeout(resolve, 80));
        const playing = window.__rbViewer.transport().playing;
        window.__rbViewer.pause();
        const after = window.__rbViewer.transport();
        window.__rbViewer.setSpeed(1);
        const resetSpeed = window.__rbViewer.transport().speed;
        window.__rbViewer.openSettings(true);
        const settingsOpen = !document.getElementById('settingsOverlay').classList.contains('hidden');
        window.__rbViewer.openSettings(false);
        return { ab, label, playing, after, resetSpeed, settingsOpen };
      })()`,
    );
    assert.deepEqual(transport.ab, { a: 1, b: 2 });
    assert.ok(transport.label.startsWith('0:02.00 / '), transport.label);
    assert.equal(transport.playing, true, 'play() starts the clock');
    assert.equal(transport.after.playing, false, 'pause() stops the clock');
    assert.equal(transport.after.speed, 0.5);
    assert.equal(transport.resetSpeed, 1);
    assert.equal(transport.settingsOpen, true);

    const domTransport = await evaluate(
      cdp,
      sessionId,
      `(async () => {
        document.getElementById('playPause').click();
        const playing = window.__rbViewer.transport().playing;
        document.getElementById('playPause').click();
        const paused = !window.__rbViewer.transport().playing;
        const wrap = document.getElementById('timelineWrap');
        const rect = wrap.getBoundingClientRect();
        const init = {
          clientX: rect.left + rect.width * 0.5,
          clientY: rect.top + rect.height * 0.5,
          bubbles: true,
          pointerId: 1,
          pointerType: 'mouse',
        };
        wrap.dispatchEvent(new PointerEvent('pointerdown', init));
        wrap.dispatchEvent(new PointerEvent('pointerup', init));
        return { playing, paused, time: window.__rbViewer.transport().time };
      })()`,
    );
    assert.equal(domTransport.playing, true, 'the play button starts the clock');
    assert.equal(domTransport.paused, true, 'the play button pauses the clock');
    assert.ok(
      Math.abs(domTransport.time - 4.45) < 0.2,
      `clicking the timeline midpoint seeks to 4.45 s, got ${domTransport.time}`,
    );
    results.library = {
      total: library.total,
      jacket,
      timeline: { bins: selected.timeline.bins, total: selected.timeline.total },
      transport: { label: transport.label, time: transport.after.time },
      domTransport,
      type4Filter,
      audio: { ...audio, sfxLoaded, sfxPlayed },
    };

    const libraryShot = await cdp.send('Page.captureScreenshot', { format: 'png' }, sessionId);
    fs.writeFileSync(path.join(OUT, 'browser-library.png'), Buffer.from(libraryShot.data, 'base64'));

    // ---- game mode: loaded state, hash parity, seek determinism --------------------------------
    await cdp.send(
      'Page.navigate',
      { url: `${base}?chart=synthetic.json&paused=1&mode=game` },
      sessionId,
    );
    await waitFor(
      cdp,
      sessionId,
      `window.__rbViewer && window.__rbViewer.ready && window.__rbViewer.loaded().loaded`,
    );

    const backend = await evaluate(cdp, sessionId, 'window.__rbViewer.backend()');
    assert.ok(backend && backend.length > 3, `backend: ${backend}`);
    results.backend = backend;

    const loaded = await evaluate(cdp, sessionId, 'window.__rbViewer.loaded()');
    assert.equal(loaded.info.notes, 20);
    assert.equal(loaded.info.kinds.switch_long, 2);
    assert.equal(loaded.info.sides[0], 11);
    assert.equal(loaded.info.sides[1], 9);
    assert.equal(loaded.options.mode, 'game');
    results.loaded = {
      notes: loaded.info.notes,
      kinds: loaded.info.kinds,
      bounds: [loaded.first_time, loaded.end_time],
    };

    const skin = await evaluate(cdp, sessionId, 'window.__rbViewer.skin()');
    if (skinDir) {
      assert.ok(skin && skin.sprites > 0, `skin failed to load from ${skinDir}`);
      assert.equal(skin.builtin, false, 'exported arcade skin must win over the builtin svg');
    } else {
      assert.ok(skin && skin.sprites > 0, 'builtin svg skin must load without an export');
      assert.equal(skin.builtin, true, 'no export must use the builtin svg skin');
    }
    results.skin = skin;

    const state = await evaluate(cdp, sessionId, 'window.__rbViewer.state()');
    assert.equal(state.loaded, true);
    assert.equal(state.options.mode, 'game');
    assert.equal(typeof state.hash, 'string');
    results.initial = { frame: state.frame, time: state.time, hash: state.hash };

    await evaluate(cdp, sessionId, 'window.__rbViewer.setTime(1.2)');
    const gameShot = await cdp.send('Page.captureScreenshot', { format: 'png' }, sessionId);
    fs.writeFileSync(path.join(OUT, 'browser-game.png'), Buffer.from(gameShot.data, 'base64'));

    const run = await evaluate(cdp, sessionId, 'window.__rbViewer.runToEnd()');
    assert.equal(run.hash, PINNED.hash, 'wasm hash must match the pinned native hash');
    assert.equal(run.events, PINNED.events);
    assert.equal(run.frame, PINNED.frame);
    results.hash = run;

    const at2a = await evaluate(cdp, sessionId, 'window.__rbViewer.setTime(2.0)');
    const at5 = await evaluate(cdp, sessionId, 'window.__rbViewer.setTime(5.0)');
    const at2b = await evaluate(cdp, sessionId, 'window.__rbViewer.setTime(2.0)');
    assert.equal(at2a.frame, 120);
    assert.equal(at5.frame, 300);
    assert.equal(at2a.frame, at2b.frame);
    assert.equal(at2a.hash, at2b.hash, 'seeking back must reproduce the same judgement log');
    assert.notEqual(at2a.hash, at5.hash);
    results.seek = { at2: at2a.frame, at5: at5.frame, stable: at2a.hash === at2b.hash };

    // ---- autoplay: both halves judge everything, through the wasm build ------------------------
    await evaluate(
      cdp,
      sessionId,
      `(async () => {
        await window.__rbViewer.setOptions('0x6b04d9dc', 0, true, 'auto');
        window.__rbViewer.setTime(2.0);
        return window.__rbViewer.loaded();
      })()`,
    );
    const autoShot = await cdp.send('Page.captureScreenshot', { format: 'png' }, sessionId);
    fs.writeFileSync(path.join(OUT, 'browser-autoplay.png'), Buffer.from(autoShot.data, 'base64'));
    const auto = await evaluate(
      cdp,
      sessionId,
      `(async () => {
        const run = window.__rbViewer.runToEnd();
        const state = window.__rbViewer.state();
        return { run, state };
      })()`,
    );
    assert.equal(auto.state.options.mode, 'auto');
    assert.equal(auto.state.game.counters[0][4], 0, 'autoplay must not miss on the local side');
    assert.equal(auto.state.game.counters[1][4], 0, 'autoplay must not miss on the opponent side');
    assert.equal(auto.state.game.counters[0][0], 11, 'every local head is JUST');
    assert.equal(auto.state.game.counters[1][0], 9, 'every opponent head is JUST');
    assert.ok(auto.state.game.counters[0][3] > 0, 'long/switch bodies are kept');
    assert.ok(auto.state.game.events > 20, 'hold/tail events are recorded');
    assert.ok(auto.state.game.score[0] > 0, 'autoplay scores');
    assert.notEqual(auto.run.hash, PINNED.hash, 'autoplay has its own judgement log');
    results.autoplay = {
      hash: auto.run.hash,
      score: auto.state.game.score,
      counters: auto.state.game.counters,
      events: auto.state.game.events,
    };

    // ---- hi-speed 2: scaled geometry, same schedule, pinned wasm hash -------------------------
    await cdp.send(
      'Page.navigate',
      { url: `${base}?chart=synthetic.json&paused=1&mode=game&hispeed=2` },
      sessionId,
    );
    await waitFor(
      cdp,
      sessionId,
      `window.__rbViewer && window.__rbViewer.ready && window.__rbViewer.loaded().loaded && window.__rbViewer.state().options.hi_speed === 2`,
    );
    const hsState = await evaluate(cdp, sessionId, 'window.__rbViewer.state()');
    assert.equal(hsState.options.hi_speed, 2, 'the hi-speed select must feed the viewer options');
    const hsDebug = await evaluate(cdp, sessionId, 'window.__rbViewer.debug()');
    const geo = hsDebug.scene.geo;
    assert.equal(geo.hi_speed, 2);
    assert.equal(geo.line_local, 1098, 'the local judgement line never moves');
    assert.equal(geo.aux_local, 871, 'the local aux line keeps its arcade pixel');
    assert.equal(geo.line_local - geo.aux_local, 227, 'the local line spacing is fixed');
    assert.equal(geo.line_opponent, 204 - 822, 'the opponent line recedes off-screen');
    assert.equal(geo.aux_opponent, 431 - 822, 'the opponent aux line recedes with it');
    assert.equal(geo.line_opponent - geo.aux_opponent, -227, 'the opponent spacing is fixed too');
    assert.equal(geo.entry_local, -546, 'the local entry follows the receded opposing line');
    assert.equal(geo.entry_opponent, 1026, 'the opponent entry stays on the fixed local line');
    // The flight *time* is unchanged: note 1 still arrives on its arcade frame.
    const hsRun = await evaluate(cdp, sessionId, 'window.__rbViewer.runToEnd()');
    assert.equal(hsRun.hash, PINNED_HISPEED2.hash, 'wasm hi-speed hash must match the pinned native hash');
    assert.equal(hsRun.events, PINNED_HISPEED2.events, 'the event count is speed-independent');
    assert.equal(hsRun.frame, PINNED_HISPEED2.frame);
    assert.notEqual(hsRun.hash, PINNED.hash, 'hi-speed moves the event pixels, so the hash differs');
    const hsShot = await cdp.send('Page.captureScreenshot', { format: 'png' }, sessionId);
    fs.writeFileSync(path.join(OUT, 'browser-hispeed.png'), Buffer.from(hsShot.data, 'base64'));
    results.hispeed = { hash: hsRun.hash, events: hsRun.events, geo };
    // Back to the arcade geometry for the rest of the checks.
    await evaluate(
      cdp,
      sessionId,
      `window.__rbViewer.setOptions('0x6b04d9dc', 0, true, 'auto', 1)`,
    );

    // ---- preview mode: every object, and a reflected object at its target pixel -----------------
    await cdp.send(
      'Page.navigate',
      { url: `${base}?chart=synthetic.json&paused=1&mode=preview&t=1.2` },
      sessionId,
    );
    await waitFor(
      cdp,
      sessionId,
      `window.__rbViewer && window.__rbViewer.ready && window.__rbViewer.loaded().loaded && window.__rbViewer.state().options.mode === 'preview'`,
    );
    const previewState = await evaluate(cdp, sessionId, 'window.__rbViewer.state()');
    assert.equal(previewState.options.mode, 'preview');
    assert.equal(previewState.hash, null);
    const debug = await evaluate(cdp, sessionId, 'window.__rbViewer.debug()');
    const scene = debug.scene;
    assert.ok(scene && Array.isArray(scene.notes) && scene.notes.length > 0);
    assert.ok(scene.notes.some((note) => note.local));
    assert.ok(scene.notes.some((note) => !note.local));
    const reflection = scene.notes.find((note) => note.index === 1);
    assert.ok(reflection, 'note 1 (reflection) must be visible in preview mode');
    assert.ok(Math.abs(reflection.x - 288) <= 2, `reflection x ${reflection.x}`);
    assert.ok(Math.abs(reflection.y - 204) <= 2, `reflection y ${reflection.y}`);
    results.preview = {
      frame: debug.frame,
      time: debug.time,
      notes: scene.notes.length,
      reflection: { x: reflection.x, y: reflection.y },
    };
    const previewShot = await cdp.send('Page.captureScreenshot', { format: 'png' }, sessionId);
    fs.writeFileSync(path.join(OUT, 'browser-preview.png'), Buffer.from(previewShot.data, 'base64'));

    // ---- option rebuild in the browser --------------------------------------------------------
    const rebuilt = await evaluate(
      cdp,
      sessionId,
      `window.__rbViewer.setOptions('0x6b04d9dc', 1, true, 'game').then((l) => ({ mode: l.options.mode, side: l.options.player_side, opponent: l.options.show_opponent }))`,
    );
    assert.deepEqual(rebuilt, { mode: 'game', side: 1, opponent: true });
    results.rebuilt = rebuilt;

    // ---- screenshot ---------------------------------------------------------------------------
    const shot = await cdp.send('Page.captureScreenshot', { format: 'png' }, sessionId);
    const png = Buffer.from(shot.data, 'base64');
    assert.ok(png.length > 10_000, `screenshot suspiciously small (${png.length} bytes)`);
    fs.writeFileSync(path.join(OUT, 'browser.png'), png);
    results.screenshot = path.join(OUT, 'browser.png');

    // ---- original arcade capture: run4 object motion ------------------------------------------
    if (arcade) {
      await cdp.send(
        'Page.navigate',
        { url: `${base}?chart=${encodeURIComponent(arcade.chart)}&paused=1&mode=game` },
        sessionId,
      );
      await waitFor(
        cdp,
        sessionId,
        `window.__rbViewer && window.__rbViewer.ready && window.__rbViewer.loaded().loaded`,
      );
      const realLoaded = await evaluate(cdp, sessionId, 'window.__rbViewer.loaded()');
      assert.equal(realLoaded.info.notes, 226, 'run4 chart note count');
      const applied = await evaluate(
        cdp,
        sessionId,
        `window.__rbViewer.setOptions('0x${arcade.seed}', ${arcade.side}, true, 'game').then((l) => ({
          notes: l.info.notes,
          side: l.options.player_side,
          opponent: l.options.show_opponent,
          mode: l.options.mode
        }))`,
      );
      assert.deepEqual(applied, { notes: 226, side: 0, opponent: true, mode: 'game' });
      await evaluate(cdp, sessionId, 'window.__rbViewer.setTime(20)');
      const arcadeShot = await cdp.send('Page.captureScreenshot', { format: 'png' }, sessionId);
      fs.writeFileSync(
        path.join(OUT, 'browser-arcade.png'),
        Buffer.from(arcadeShot.data, 'base64'),
      );

      const report = await evaluate(
        cdp,
        sessionId,
        `window.__rbViewer.validateCapture(${JSON.stringify(arcade.obsJson)}, 0)`,
      );
      assert.equal(report.rows, arcade.rows.length);
      assert.equal(report.rows, 32862);
      assert.equal(report.route_unexplained, 0, 'route-level unexplained observations');
      assert.ok(report.route_waiting_bad <= 5, 'waiting positions must be the entry point');
      const moving =
        report.route_exact +
        report.route_late_one +
        report.route_early_one +
        report.route_subpixel +
        report.route_unexplained;
      assert.ok(
        report.route_exact / moving >= 0.99,
        `route exact share ${(100 * report.route_exact) / moving}%`,
      );
      assert.equal(
        report.exact +
          report.late_one +
          report.early_one +
          report.subpixel +
          report.missing +
          report.unexplained,
        report.rows - report.judged_rows,
        'every unjudged frame-level observation must be classified',
      );
      assert.ok(report.unexplained <= report.rows / 100, 'frame-level unexplained bound');
      assert.ok(report.missing <= 300, 'MISS-edge missing bound');

      // Same fixed run4 numbers as the native `arcade` test: the wasm/native parity gate for both
      // the route model and the comparison itself.
      assert.equal(report.judged_rows, 166);
      assert.equal(report.route_exact, 25767);
      assert.equal(report.route_late_one, 235);
      assert.equal(report.route_early_one, 0);
      assert.equal(report.route_subpixel, 0);
      assert.equal(report.route_waiting_ok, 6860);
      assert.equal(report.route_waiting_bad, 0);
      assert.equal(report.route_unexplained, 0);
      assert.equal(report.exact, 31850);
      assert.equal(report.late_one, 441);
      assert.equal(report.early_one, 14);
      assert.equal(report.subpixel, 61);
      assert.equal(report.missing, 198);
      assert.equal(report.unexplained, 132);
      results.arcade = {
        chart: arcade.chart,
        seed: arcade.seed,
        side: arcade.side,
        rows: report.rows,
        judged_rows: report.judged_rows,
        frames: report.frames,
        frame_level: {
          exact: report.exact,
          late_one: report.late_one,
          early_one: report.early_one,
          subpixel: report.subpixel,
          missing: report.missing,
          unexplained: report.unexplained,
        },
        route: {
          exact: report.route_exact,
          late_one: report.route_late_one,
          early_one: report.route_early_one,
          subpixel: report.route_subpixel,
          waiting_ok: report.route_waiting_ok,
          waiting_bad: report.route_waiting_bad,
          unexplained: report.route_unexplained,
        },
      };
      fs.writeFileSync(
        path.join(OUT, 'browser-arcade.json'),
        JSON.stringify(report, null, 2),
      );
    } else {
      results.arcade = null;
      console.error('RB_FIXTURE_DIR not set: original-arcade comparison skipped');
    }

    // ---- run1a: route-level comparison through the wasm build ----------------------------------
    // The uncapped capture has float positions and a route counter that is not frame-aligned, so
    // this uses `validateRouteCapture` (compare_route_float). The rows are fetched from the chart
    // directory instead of being embedded in the CDP expression.
    if (routeArcade) {
      await cdp.send(
        'Page.navigate',
        { url: `${base}?chart=${encodeURIComponent(routeArcade.chart)}&paused=1&mode=game` },
        sessionId,
      );
      await waitFor(
        cdp,
        sessionId,
        `window.__rbViewer && window.__rbViewer.ready && window.__rbViewer.loaded().loaded`,
      );
      const routeLoaded = await evaluate(cdp, sessionId, 'window.__rbViewer.loaded()');
      assert.equal(routeLoaded.info.notes, 1060, 'run1a chart note count');
      await evaluate(
        cdp,
        sessionId,
        `window.__rbViewer.setOptions('0x${routeArcade.seed}', ${routeArcade.side}, true, 'game')`,
      );
      const routeReport = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const text = await (await fetch('/api/chart?path=${routeArcade.obsFile}')).text();
          return window.__rbViewer.validateRouteCapture(text);
        })()`,
      );
      assert.equal(routeReport.rows, routeArcade.rows);
      assert.equal(routeReport.rows, 114004);
      assert.equal(routeReport.judged_rows, 1748);
      assert.deepEqual(routeReport.route_lag, [97096, 4917, 17, 0, 0, 0, 0, 0, 0]);
      assert.equal(routeReport.route_resting, 0);
      assert.equal(routeReport.route_rewrite_rows, 276);
      assert.deepEqual(routeReport.route_rewrite_notes, [200, 883]);
      assert.equal(routeReport.route_waiting_ok, 9950);
      assert.equal(routeReport.route_waiting_bad, 0);
      assert.equal(routeReport.route_unexplained, 0);
      results.arcade_run1a = {
        chart: routeArcade.chart,
        seed: routeArcade.seed,
        side: routeArcade.side,
        rows: routeReport.rows,
        judged_rows: routeReport.judged_rows,
        route_lag: routeReport.route_lag,
        route_rewrite_rows: routeReport.route_rewrite_rows,
        route_rewrite_notes: routeReport.route_rewrite_notes,
        route_waiting_ok: routeReport.route_waiting_ok,
        route_waiting_bad: routeReport.route_waiting_bad,
        route_unexplained: routeReport.route_unexplained,
      };
      fs.writeFileSync(
        path.join(OUT, 'browser-arcade-run1a.json'),
        JSON.stringify(routeReport, null, 2),
      );
    } else {
      results.arcade_run1a = null;
      console.error('run1a fixture missing: route-level capture comparison skipped');
    }

    // ---- page errors --------------------------------------------------------------------------
    const pageErrors = cdp.events
      .filter((event) => event.method === 'Runtime.exceptionThrown')
      .map((event) => event.params.exceptionDetails?.exception?.description || event.params.text);
    const consoleErrors = cdp.events
      .filter(
        (event) =>
          event.method === 'Runtime.consoleAPICalled' &&
          event.params.type === 'error' &&
          event.sessionId === sessionId,
      )
      .map((event) =>
        event.params.args
          .map((arg) => arg.value ?? arg.description ?? '')
          .join(' '),
      );
    assert.deepEqual(pageErrors, [], 'page exceptions');
    assert.deepEqual(consoleErrors, [], 'console errors');
    results.errors = { page: pageErrors, console: consoleErrors };

    fs.writeFileSync(path.join(OUT, 'browser-results.json'), JSON.stringify(results, null, 2));
    console.log(JSON.stringify(results, null, 2));
  } finally {
    cdp.close();
    chrome.kill('SIGTERM');
    server.kill('SIGTERM');
  }
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
