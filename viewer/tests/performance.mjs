#!/usr/bin/env node
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const CHROMIUM = process.env.CHROMIUM || 'chromium';
const CHARTS = path.resolve(
  process.env.RB_BENCH_CHARTS || path.join(ROOT, 'tests', 'fixtures'),
);
const CHART = process.env.RB_BENCH_CHART || 'synthetic.json';
const START_TIME = Number.parseFloat(process.env.RB_BENCH_START || '0');
const CALLS = Number.parseInt(process.env.RB_BENCH_CALLS || '600', 10);
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function requireBuild() {
  const wasm = path.join(ROOT, 'www', 'pkg', 'rbviewer_bg.wasm');
  if (!fs.existsSync(wasm)) throw new Error(`missing ${wasm}; run scripts/build.sh first`);
  if (!Number.isInteger(CALLS) || CALLS < 1) throw new Error('RB_BENCH_CALLS must be a positive integer');
  if (!Number.isFinite(START_TIME)) throw new Error('RB_BENCH_START must be finite');
  if (!fs.existsSync(CHARTS)) throw new Error(`chart directory not found: ${CHARTS}`);
}

class Cdp {
  constructor(url) {
    this.ws = new WebSocket(url);
    this.nextId = 1;
    this.pending = new Map();
    this.ws.addEventListener('message', (event) => {
      const message = JSON.parse(event.data);
      if (!message.id) return;
      const pending = this.pending.get(message.id);
      if (!pending) return;
      this.pending.delete(message.id);
      if (message.error) pending.reject(new Error(message.error.message));
      else pending.resolve(message.result);
    });
    this.ws.addEventListener('close', () => {
      for (const pending of this.pending.values()) pending.reject(new Error('CDP socket closed'));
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
    const promise = new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }));
    this.ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    return promise;
  }

  close() {
    this.ws.close();
  }
}

async function evaluate(cdp, sessionId, expression) {
  const result = await cdp.send(
    'Runtime.evaluate',
    { expression, returnByValue: true, awaitPromise: true },
    sessionId,
  );
  if (result.exceptionDetails) {
    throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.text);
  }
  return result.result?.value;
}

async function startServer() {
  const child = spawn(
    'python3',
    [
      '-I',
      'scripts/serve.py',
      '--root',
      'www',
      '--charts',
      CHARTS,
      '--skin',
      process.env.RB_SKIN_DIR || '',
      '--port',
      '0',
    ],
    { cwd: ROOT, stdio: ['ignore', 'ignore', 'pipe'] },
  );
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
      `--use-angle=${process.env.RB_ANGLE || 'gl'}`,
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
      if (lines.length >= 2) return { child, wsUrl: `ws://127.0.0.1:${lines[0]}${lines[1]}` };
    }
    if (child.exitCode !== null) break;
    await sleep(50);
  }
  child.kill('SIGTERM');
  throw new Error(`Chromium did not expose a DevTools endpoint:\n${stderr.slice(-2000)}`);
}

async function waitFor(cdp, sessionId, expression) {
  const deadline = Date.now() + 20000;
  while (Date.now() < deadline) {
    if (await evaluate(cdp, sessionId, expression)) return;
    await sleep(50);
  }
  throw new Error(`timeout waiting for ${expression}`);
}

async function main() {
  requireBuild();
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'rbviewer-perf-'));
  const { child: server, port } = await startServer();
  const { child: chrome, wsUrl } = await startChrome(profile);
  const cdp = new Cdp(wsUrl);

  try {
    await cdp.open();
    const url = `http://127.0.0.1:${port}/?chart=${encodeURIComponent(CHART)}&paused=1&mode=preview`;
    const { targetId } = await cdp.send('Target.createTarget', { url });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    await cdp.send('Runtime.enable', {}, sessionId);
    await waitFor(
      cdp,
      sessionId,
      'Boolean(window.__rbViewer?.ready && window.__rbViewer.loaded()?.loaded)',
    );

    const result = await evaluate(
      cdp,
      sessionId,
      `(async () => {
        const calls = ${CALLS};
        window.__rbViewer.setTime(${START_TIME});
        for (let i = 0; i < 120; i += 1) window.__rbViewer.tick(performance.now());
        const pausedStart = performance.now();
        for (let i = 0; i < calls; i += 1) {
          window.__rbViewer.tick(pausedStart + i * 0.01);
        }
        const pausedMs = performance.now() - pausedStart;

        window.__rbViewer.setTime(${START_TIME});
        window.__rbViewer.play();
        const playbackStart = performance.now();
        const base = performance.now();
        for (let i = 0; i < calls; i += 1) {
          window.__rbViewer.tick(base + i * (1000 / 60));
        }
        window.__rbViewer.pause();
        const playbackMs = performance.now() - playbackStart;
        const playbackState = window.__rbViewer.state();
        await window.__rbViewer.setOptions('0x6b04d9dc', 0, true, 'game');
        const determinism = window.__rbViewer.runToEnd();
        return {
          schema: 1,
          chart: ${JSON.stringify(CHART)},
          start_time: ${START_TIME},
          backend: window.__rbViewer.backend(),
          calls,
          paused: { ms: pausedMs, calls_per_second: calls / pausedMs * 1000 },
          playback: { ms: playbackMs, frames_per_second: calls / playbackMs * 1000 },
          state: {
            frame: playbackState.frame,
            time: playbackState.time,
            visible: playbackState.visible,
          },
          determinism,
          diagnostics: window.__rbViewer.diagnostics(),
        };
      })()`,
    );
    console.log(JSON.stringify(result, null, 2));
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
