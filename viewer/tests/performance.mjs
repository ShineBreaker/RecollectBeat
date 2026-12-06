#!/usr/bin/env node
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Cdp, ROOT, requireBuild, sleep, startChrome, startServer } from './browser-driver.mjs';

const CHARTS = path.resolve(
  process.env.RB_BENCH_CHARTS || path.join(ROOT, 'tests', 'fixtures'),
);
const CHART = process.env.RB_BENCH_CHART || 'synthetic.json';
const START_TIME = Number.parseFloat(process.env.RB_BENCH_START || '0');
const CALLS = Number.parseInt(process.env.RB_BENCH_CALLS || '600', 10);

function checkBenchmarkInputs() {
  if (!Number.isInteger(CALLS) || CALLS < 1) throw new Error('RB_BENCH_CALLS must be a positive integer');
  if (!Number.isFinite(START_TIME)) throw new Error('RB_BENCH_START must be finite');
  if (!fs.existsSync(CHARTS)) throw new Error(`chart directory not found: ${CHARTS}`);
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
  checkBenchmarkInputs();
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'rbviewer-perf-'));
  const { child: server, port } = await startServer(CHARTS, process.env.RB_SKIN_DIR);
  const { child: chrome, wsUrl } = await startChrome(profile, 'gl');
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
