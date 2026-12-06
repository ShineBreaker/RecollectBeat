import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const CHROMIUM = process.env.CHROMIUM || 'chromium';

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export function requireBuild() {
  const wasm = path.join(ROOT, 'www', 'pkg', 'rbviewer_bg.wasm');
  if (!fs.existsSync(wasm)) {
    throw new Error(`missing ${wasm}; run scripts/build.sh first`);
  }
}

export async function startServer(chartsDir, skinDir, libraryDir) {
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

export async function startChrome(profile, defaultAngle = 'swiftshader') {
  const child = spawn(
    CHROMIUM,
    [
      '--headless=new',
      '--no-sandbox',
      '--disable-dev-shm-usage',
      '--use-gl=angle',
      // SwiftShader is the GPU-less default; some drivers return a null WebGL2 context for it,
      // so RB_ANGLE can select another ANGLE backend (for example `gl`) on those machines.
      `--use-angle=${process.env.RB_ANGLE || defaultAngle}`,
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

export class Cdp {
  constructor(url, events = null) {
    this.ws = new WebSocket(url);
    this.nextId = 1;
    this.pending = new Map();
    this.events = events;
    this.ws.addEventListener('message', (event) => {
      const message = JSON.parse(event.data);
      if (message.id) {
        const pending = this.pending.get(message.id);
        if (!pending) return;
        this.pending.delete(message.id);
        if (message.error) pending.reject(new Error(`${pending.method}: ${message.error.message}`));
        else pending.resolve(message.result);
      } else {
        this.events?.push(message);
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
