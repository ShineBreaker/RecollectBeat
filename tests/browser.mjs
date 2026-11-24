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
import { spawn } from 'node:child_process';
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

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function requireBuild() {
  const wasm = path.join(ROOT, 'www', 'pkg', 'rbviewer_bg.wasm');
  if (!fs.existsSync(wasm)) {
    throw new Error(`missing ${wasm}; run scripts/build.sh first`);
  }
}

async function startServer(chartsDir, skinDir) {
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
  if (skinDir) args.push('--skin', skinDir);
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
      '--use-angle=swiftshader',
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

/// Read the run4 arcade capture from the RecollectBeat fixture directory into the browser-test
/// chart directory. Returns null when the fixture is not configured.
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
  const skinDir = process.env.RB_SKIN_DIR ? path.resolve(process.env.RB_SKIN_DIR) : null;
  const { child: server, port } = await startServer(chartsDir, skinDir);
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

    // ---- game mode: loaded state, hash parity, seek determinism --------------------------------
    await cdp.send('Page.navigate', { url: `${base}?chart=synthetic.json&paused=1` }, sessionId);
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
    } else {
      assert.equal(skin, null, 'no skin must fall back to geometry');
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
        { url: `${base}?chart=${encodeURIComponent(arcade.chart)}&paused=1` },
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
      assert.equal(report.exact, 31840);
      assert.equal(report.late_one, 442);
      assert.equal(report.early_one, 14);
      assert.equal(report.subpixel, 61);
      assert.equal(report.missing, 198);
      assert.equal(report.unexplained, 141);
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
