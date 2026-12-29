// End-to-end smoke test: serve the built viewer, drive headless Chromium over CDP, and verify
// that the wasm build plays the synthetic chart and produces the same judgement hash as the
// native helper.
//
// No npm dependencies: Node 26 has fetch and WebSocket. Chromium must support WebGL2; the test
// launches it with SwiftShader so it also works on machines without a GPU.
//
// scripts/build.sh
// node tests/browser.mjs
//
// The screenshot is written to tests/output/browser.png (gitignored).

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Cdp, ROOT, requireBuild, sleep, startChrome, startServer } from './browser-driver.mjs';

const OUT = path.join(ROOT, 'tests', 'output');
const PINNED = JSON.parse(
  fs.readFileSync(path.join(ROOT, 'tests', 'fixtures', 'synthetic.game-hash.txt'), 'utf8'),
);
const PINNED_HISPEED2 = JSON.parse(
  fs.readFileSync(path.join(ROOT, 'tests', 'fixtures', 'synthetic.game-hash-hispeed2.txt'), 'utf8'),
);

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
/// The browser test uses this synthetic fixture so it stays independent of any local
/// package library. The OGG is generated with ffmpeg when available; audio assertions
/// are skipped otherwise.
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
    tags: ['悠久のリフレシア'],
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
          tags: ['悠久のリフレシア'],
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
  const cdp = new Cdp(wsUrl, []);
  const results = {};

  try {
    await cdp.open();
    const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
    await cdp.send('Page.enable', {}, sessionId);
    await cdp.send('Runtime.enable', {}, sessionId);
    await cdp.send('Log.enable', {}, sessionId);
    // Headless Chromium defaults to en-US; pin the fresh-profile preference to the Chinese
    // baseline while keeping an explicitly stored language intact across reloads.
    await cdp.send(
      'Page.addScriptToEvaluateOnNewDocument',
      {
        source: `try {
          if (!localStorage.getItem('recollectbeat.language')) {
            localStorage.setItem('recollectbeat.language', 'zh-CN');
          }
        } catch {}`,
      },
      sessionId,
    );
    await cdp.send(
      'Emulation.setDeviceMetricsOverride',
      { width: 1400, height: 1000, deviceScaleFactor: 1, mobile: false },
      sessionId,
    );

    const base = `http://127.0.0.1:${port}/`;

    // ---- default page: AutoPlay + the full-library surface -------------------------------------
    await cdp.send('Page.navigate', { url: base }, sessionId);
    await waitFor(cdp, sessionId, 'window.__rbViewer && window.__rbViewer.ready');
    const context = await evaluate(
      cdp,
      sessionId,
      'document.querySelector("#canvas").getContext("webgl2").getContextAttributes()',
    );
    assert.equal(context.alpha, false, 'the canvas is opaque');
    assert.equal(context.antialias, false, 'the art is already authored; skip MSAA');
    assert.equal(context.depth, false, 'the playfield is a 2D painter-order render');
    assert.equal(context.stencil, false);
    assert.equal(context.desynchronized, true, 'the game canvas requests the low-latency path');
    assert.equal(context.powerPreference, 'high-performance');
    const defaultState = await evaluate(cdp, sessionId, 'window.__rbViewer.state()');
    assert.equal(defaultState.options.mode, 'auto', 'the web page defaults to AutoPlay');
    assert.equal(defaultState.options.show_opponent, false, 'the opponent half is hidden by default');
    assert.equal(defaultState.options.fall_mode, 'arcade', 'arcade fall remains the default');
    await evaluate(cdp, sessionId, "(() => { const control = document.querySelector('#fallMode'); control.value = 'vertical'; control.dispatchEvent(new Event('change', { bubbles: true })); })()");
    await waitFor(cdp, sessionId, "window.__rbViewer.state().options.fall_mode === 'vertical'");
    await evaluate(cdp, sessionId, "(() => { const control = document.querySelector('#fallMode'); control.value = 'arcade'; control.dispatchEvent(new Event('change', { bubbles: true })); })()");
    await waitFor(cdp, sessionId, "window.__rbViewer.state().options.fall_mode === 'arcade'");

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
          await window.__rbViewer.play();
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
        await window.__rbViewer.play();
        let playing = window.__rbViewer.transport().playing;
        for (let i = 0; i < 50 && !playing; i += 1) {
          await new Promise((resolve) => setTimeout(resolve, 10));
          playing = window.__rbViewer.transport().playing;
        }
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
        let playing = window.__rbViewer.transport().playing;
        for (let i = 0; i < 50 && !playing; i += 1) {
          await new Promise((resolve) => setTimeout(resolve, 10));
          playing = window.__rbViewer.transport().playing;
        }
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
        const { first_time, end_time } = window.__rbViewer.loaded();
        return { playing, paused, time: window.__rbViewer.transport().time, midpoint: (first_time + end_time) / 2 };
      })()`,
    );
    assert.equal(domTransport.playing, true, 'the play button starts the clock');
    assert.equal(domTransport.paused, true, 'the play button pauses the clock');
    assert.ok(
      Math.abs(domTransport.time - domTransport.midpoint) < 0.2,
      `clicking the timeline midpoint seeks to ${domTransport.midpoint} s, got ${domTransport.time}`,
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

    // ---- language switching and persistence ------------------------------------------------
    const initialLanguage = await evaluate(
      cdp,
      sessionId,
      `({
        lang: document.documentElement.lang,
        stored: localStorage.getItem('recollectbeat.language'),
        settings: document.getElementById('settingsToggle').textContent,
        count: document.getElementById('libraryCount').textContent,
      })`,
    );
    assert.deepEqual(initialLanguage, {
      lang: 'zh-CN',
      stored: 'zh-CN',
      settings: '设置',
      count: '1 首',
    });

    const seedStatus = await evaluate(
      cdp,
      sessionId,
      `(async () => {
        await window.__rbViewer.setOptions('bad', 0, false, 'auto');
        return {
          status: document.getElementById('status').textContent,
          visible: !document.getElementById('status').classList.contains('hidden'),
        };
      })()`,
    );
    assert.equal(seedStatus.visible, true);
    assert.equal(seedStatus.status, '种子必须是 0–0xffffffff 之间的整数');

    const switchLanguage = (value) => evaluate(
      cdp,
      sessionId,
      `(async () => {
        const select = document.getElementById('language');
        select.value = ${JSON.stringify(value)};
        select.dispatchEvent(new Event('change', { bubbles: true }));
        await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        return {
          lang: document.documentElement.lang,
          stored: localStorage.getItem('recollectbeat.language'),
          settings: document.getElementById('settingsToggle').textContent,
          count: document.getElementById('libraryCount').textContent,
          status: document.getElementById('status').textContent,
          seedLabel: document.querySelector('label[for="seed"]').textContent,
        };
      })()`,
    );

    const english = await switchLanguage('en');
    assert.equal(english.lang, 'en');
    assert.equal(english.stored, 'en');
    assert.equal(english.settings, 'Settings');
    assert.equal(english.count, '1 song');
    assert.equal(english.status, 'Seed must be an integer between 0 and 0xffffffff');
    assert.equal(english.seedLabel, 'Random Seed');

    const japanese = await switchLanguage('ja');
    assert.equal(japanese.lang, 'ja');
    assert.equal(japanese.stored, 'ja');
    assert.equal(japanese.settings, '設定');
    assert.equal(japanese.count, '1曲');
    assert.equal(japanese.status, 'シードは0〜0xffffffffの整数である必要があります');

    const backToChinese = await switchLanguage('zh-CN');
    assert.equal(backToChinese.lang, 'zh-CN');
    assert.equal(backToChinese.stored, 'zh-CN');
    assert.equal(backToChinese.settings, '设置');
    assert.equal(backToChinese.count, '1 首');
    assert.equal(backToChinese.status, '种子必须是 0–0xffffffff 之间的整数');

    // A stored preference survives a reload; the bootstrap script only fills an empty value.
    await switchLanguage('en');
    await cdp.send('Page.reload', {}, sessionId);
    await waitFor(cdp, sessionId, 'window.__rbViewer && window.__rbViewer.ready');
    const afterReload = await evaluate(
      cdp,
      sessionId,
      `({
        lang: document.documentElement.lang,
        stored: localStorage.getItem('recollectbeat.language'),
        settings: document.getElementById('settingsToggle').textContent,
      })`,
    );
    assert.deepEqual(afterReload, { lang: 'en', stored: 'en', settings: 'Settings' });
    const restored = await switchLanguage('zh-CN');
    assert.equal(restored.lang, 'zh-CN');
    assert.equal(restored.stored, 'zh-CN');
    results.i18n = { initialLanguage, english, japanese, backToChinese, afterReload };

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
    if (process.env.RB_ANIM_DIR) {
      assert.ok(skin.animationScenes > 0, 'external animation scenes must reach the GPU');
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
        return { run, state, events: window.__rbViewer.events().events };
      })()`,
    );
    assert.equal(auto.state.options.mode, 'auto');
    assert.equal(auto.state.game.counters[0][4], 0, 'autoplay must not miss on the local side');
    assert.equal(auto.state.game.counters[1][4], 0, 'autoplay must not miss on the opponent side');
    for (const [side, heads] of [11, 9].entries()) {
      const just = auto.events.filter(([, player, , , grade]) => player === side && grade === 0);
      assert.equal(just.filter((event) => event[3] === 'hit').length, heads);
      assert.equal(just.filter((event) => event[3] === 'point-keep').length, 2);
      assert.equal(auto.state.game.counters[side][0], heads + 2);
    }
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
    assert.equal(geo.line_opponent, 204 - 894, 'the opponent line recedes off-screen');
    assert.equal(geo.aux_opponent, 431 - 894, 'the opponent aux line recedes with it');
    assert.equal(geo.line_opponent - geo.aux_opponent, -227, 'the opponent spacing is fixed too');
    assert.equal(geo.entry_local, 276 - 894, 'the local entry follows the receded opposing line');
    assert.equal(geo.entry_opponent, 1026, 'the opponent entry stays on the fixed local line');
    assert.equal(geo.border_local, 1222 + 124, 'the lower semantic border moves down');
    assert.equal(geo.border_opponent, 80 - 894, 'the upper semantic border recedes');
    assert.equal(geo.caption_inset, 140, 'lower ordinary captions use e50');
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
 `window.__rbViewer.setOptions('', 0, true, 'auto', 1)`,
    );

    // ---- track perspective, lane cover and scene scale (WebGL pixels + DOM controls) ------------
    const tiltInit = await evaluate(
      cdp,
      sessionId,
      `(() => {
        const $ = (id) => document.getElementById(id);
        const initial = {
          checked: $('tiltTrack').checked,
          tiltDisabled: $('trackTiltDeg').disabled,
          tiltLabel: $('trackTiltDegValue').textContent,
          coverLabel: $('laneCoverPercentValue').textContent,
          scaleLabel: $('sceneScaleValue').textContent,
          hasMethod: typeof window.__rbViewer.setPerspective === 'function',
        };
        window.__rbViewer.openSettings(true);
        window.__rbViewer.setTime(1.2);
        const src = $('canvas');
        const probe = document.createElement('canvas');
        probe.width = src.width;
        probe.height = src.height;
        const ctx = probe.getContext('2d', { willReadFrequently: true });
        const grab = () => {
          ctx.drawImage(src, 0, 0);
          return new Uint8ClampedArray(ctx.getImageData(0, 0, probe.width, probe.height).data);
        };
        const diffCount = (a, b) => {
          let diff = 0;
          for (let i = 0; i < a.length; i += 4) {
            if (a[i] !== b[i] || a[i + 1] !== b[i + 1] || a[i + 2] !== b[i + 2]) diff++;
          }
          return diff;
        };
        const baseline = grab();
        window.__rbPerspectiveProbe = { grab, diffCount, baseline };
        const returned = window.__rbViewer.setPerspective(true, 45, 0, 1);
        const tilted = grab();
        return {
          initial,
          landscape: src.width > src.height,
          tiltDiffPixels: diffCount(baseline, tilted),
          returned,
          ui: {
            checked: $('tiltTrack').checked,
            disabled: $('trackTiltDeg').disabled,
            tiltLabel: $('trackTiltDegValue').textContent,
          },
        };
      })()`,
    );
    assert.deepEqual(tiltInit.initial, {
      checked: false,
      tiltDisabled: true,
      tiltLabel: '45°',
      coverLabel: '0%',
      scaleLabel: '1.00',
      hasMethod: true,
    }, 'perspective controls keep 2D defaults');
    assert.equal(tiltInit.landscape, true, 'test viewport is landscape so tilt applies');
    assert.deepEqual(tiltInit.returned, {
      enabled: true, tiltDeg: 45, laneCoverPercent: 0, sceneScale: 1,
    });
    assert.deepEqual(tiltInit.ui, { checked: true, disabled: false, tiltLabel: '45°' });
    assert.ok(tiltInit.tiltDiffPixels > 5000, `3D tilt changes the rendered playfield (${tiltInit.tiltDiffPixels} px)`);

    const perspectiveRest = await evaluate(
      cdp,
      sessionId,
      `(() => {
        const $ = (id) => document.getElementById(id);
        const { grab, diffCount, baseline } = window.__rbPerspectiveProbe;
        const fireInput = (el, value) => {
          el.value = value;
          el.dispatchEvent(new Event('input', { bubbles: true }));
        };
        $('tiltTrack').click();
        const afterUncheckDiff = diffCount(baseline, grab());
        const uncheckDisabled = $('trackTiltDeg').disabled;

        fireInput($('laneCoverPercent'), '30');
        const coverDiff = diffCount(baseline, grab());
        const coverLabel = $('laneCoverPercentValue').textContent;
        const coverEnabledWhileTiltOff = !$('laneCoverPercent').disabled;

        fireInput($('laneCoverPercent'), '0');
        fireInput($('sceneScale'), '1.20');
        const scaleDiff = diffCount(baseline, grab());
        const scaleLabel = $('sceneScaleValue').textContent;
        const scaleEnabledWhileTiltOff = !$('sceneScale').disabled;

        window.__rbViewer.setPerspective(true, 52, 25, 1.1);
        const comboLabels = [
          $('trackTiltDegValue').textContent,
          $('laneCoverPercentValue').textContent,
          $('sceneScaleValue').textContent,
        ];
        window.__rbViewer.setPerspective(false, 45, 0, 1);
        const restoredDiff = diffCount(baseline, grab());
        window.__rbViewer.openSettings(false);
        delete window.__rbPerspectiveProbe;
        return {
          afterUncheckDiff, uncheckDisabled,
          coverDiff, coverLabel, coverEnabledWhileTiltOff,
          scaleDiff, scaleLabel, scaleEnabledWhileTiltOff,
          comboLabels, restoredDiff,
        };
      })()`,
    );
    assert.equal(perspectiveRest.afterUncheckDiff, 0, 'unchecking tilt restores exact 2D pixels');
    assert.equal(perspectiveRest.uncheckDisabled, true);
    assert.ok(perspectiveRest.coverDiff > 5000, 'lane cover renders without tiltTrack');
    assert.equal(perspectiveRest.coverLabel, '30%');
    assert.equal(perspectiveRest.coverEnabledWhileTiltOff, true);
    assert.ok(perspectiveRest.scaleDiff > 5000, 'scene scale renders without tiltTrack');
    assert.equal(perspectiveRest.scaleLabel, '1.20');
    assert.equal(perspectiveRest.scaleEnabledWhileTiltOff, true);
    assert.deepEqual(perspectiveRest.comboLabels, ['52°', '25%', '1.10']);
    assert.equal(perspectiveRest.restoredDiff, 0, 'resetting perspective restores exact 2D pixels');
    // Unobstructed 3D shots: settings closed, and only temporary library/viewport changes that
    // are restored in `finally` before the next test section runs.
    const baseShotInfo = await evaluate(
      cdp,
      sessionId,
      `(async () => {
        const nextFrame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
        window.__rbViewer.openSettings(false);
        window.__rbViewer.setTime(1.2);
        window.__rbViewer.setPerspective(true, 45, 0, 1);
        await nextFrame();
        return {
          settingsHidden: document.getElementById('settingsOverlay').classList.contains('hidden'),
          libraryCollapsed: document.body.classList.contains('library-collapsed'),
          clientWidth: document.getElementById('canvas').clientWidth,
        };
      })()`,
    );
    assert.equal(baseShotInfo.settingsHidden, true, 'settings closed for unobstructed screenshot');
    const basePerspectiveShot = await cdp.send('Page.captureScreenshot', { format: 'png' }, sessionId);
    fs.writeFileSync(
      path.join(OUT, 'browser-perspective.png'),
      Buffer.from(basePerspectiveShot.data, 'base64'),
    );

    const takePerspectiveShot = async (filename, setupJs) => {
      const info = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const nextFrame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
          window.__rbViewer.openSettings(false);
          await new Promise((r) => setTimeout(r, 320));
          await nextFrame();
          ${setupJs}
          await nextFrame();
          const canvas = document.getElementById('canvas');
          return {
            settingsHidden: document.getElementById('settingsOverlay').classList.contains('hidden'),
            libraryCollapsed: document.body.classList.contains('library-collapsed'),
            clientWidth: canvas.clientWidth,
            clientHeight: canvas.clientHeight,
            time: window.__rbViewer.state().time,
            mode: window.__rbViewer.state().options.mode,
          };
        })()`,
      );
      assert.equal(info.settingsHidden, true, `${filename}: settings must be closed`);
      assert.equal(info.libraryCollapsed, true, `${filename}: library drawer must be collapsed`);
      assert.equal(info.clientWidth, 1600, `${filename}: canvas spans full 1600px viewport width`);
      const shot = await cdp.send('Page.captureScreenshot', { format: 'png' }, sessionId);
      const filePath = path.join(OUT, filename);
      fs.writeFileSync(filePath, Buffer.from(shot.data, 'base64'));
      return info;
    };

    const landscapeShots = {};
    await cdp.send(
      'Emulation.setDeviceMetricsOverride',
      { width: 1600, height: 720, deviceScaleFactor: 1, mobile: false },
      sessionId,
    );
    try {
      await evaluate(
        cdp,
        sessionId,
        `(() => {
          if (!document.body.classList.contains('library-collapsed')) {
            document.getElementById('libraryToggle').click();
          }
        })()`,
      );
      landscapeShots.tilt45 = await takePerspectiveShot(
        'browser-perspective-1600x720-tilt45.png',
        'window.__rbViewer.setTime(1.2); window.__rbViewer.setPerspective(true, 45, 0, 1);',
      );
      landscapeShots.cover35 = await takePerspectiveShot(
        'browser-perspective-1600x720-cover35.png',
        'window.__rbViewer.setTime(1.2); window.__rbViewer.setPerspective(true, 45, 35, 1.04);',
      );
      landscapeShots.autoplay = await takePerspectiveShot(
        'browser-perspective-1600x720-autoplay.png',
        "window.__rbViewer.setOptions('', 0, true, 'auto', 1); window.__rbViewer.setTime(0.4); window.__rbViewer.setTime(2.0); window.__rbViewer.setPerspective(true, 45, 0, 1);",
      );
      assert.equal(landscapeShots.autoplay.mode, 'auto');
      assert.ok(Math.abs(landscapeShots.autoplay.time - 2) < 1e-6, 'autoplay shot stays at t=2.0');
    } finally {
      await cdp.send(
        'Emulation.setDeviceMetricsOverride',
        { width: 1400, height: 1000, deviceScaleFactor: 1, mobile: false },
        sessionId,
      );
      const restoredLayout = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const wantCollapsed = ${JSON.stringify(baseShotInfo.libraryCollapsed)};
          if (document.body.classList.contains('library-collapsed') !== wantCollapsed) {
            document.getElementById('libraryToggle').click();
          }
          await new Promise((r) => setTimeout(r, 350));
          window.__rbViewer.setPerspective(false, 45, 0, 1);
          window.__rbViewer.openSettings(false);
          return {
            libraryCollapsed: document.body.classList.contains('library-collapsed'),
            clientWidth: document.getElementById('canvas').clientWidth,
          };
        })()`,
      );
      assert.equal(restoredLayout.libraryCollapsed, baseShotInfo.libraryCollapsed);
      assert.equal(restoredLayout.clientWidth, baseShotInfo.clientWidth, 'viewport width restored');
    }

    results.perspective = {
      tiltDiffPixels: tiltInit.tiltDiffPixels,
      coverDiffPixels: perspectiveRest.coverDiff,
      scaleDiffPixels: perspectiveRest.scaleDiff,
      screenshot: path.join(OUT, 'browser-perspective.png'),
      landscapeScreenshots: {
        tilt45: path.join(OUT, 'browser-perspective-1600x720-tilt45.png'),
        cover35: path.join(OUT, 'browser-perspective-1600x720-cover35.png'),
        autoplay: path.join(OUT, 'browser-perspective-1600x720-autoplay.png'),
      },
      landscapeInfo: landscapeShots,
    };

    // ---- preview mode: every object, and a reflected object at its target pixel -----------------
    await cdp.send(
      'Page.navigate',
      { url: `${base}?chart=synthetic.json&paused=1&mode=preview&t=${71 / 60}` },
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
    assert.equal(reflection.c0, 1, 'reflected tap reaches the line before the arrival-step judgement');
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
      assert.equal(report.exact, 32073);
      assert.equal(report.late_one, 220);
      assert.equal(report.early_one, 14);
      assert.equal(report.subpixel, 61);
      assert.equal(report.missing, 198);
      assert.equal(report.unexplained, 130);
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

    // ---- timing deviation, audio offset and calibration panel --------------------------------
    await evaluate(
      cdp,
      sessionId,
      `(() => {
        localStorage.setItem('recollectbeat.audioOffsetMs', '9999');
        localStorage.setItem('recollectbeat.showTiming', 'false');
        return true;
      })()`,
    );
    await cdp.send('Page.navigate', { url: base }, sessionId);
    await waitFor(cdp, sessionId, 'window.__rbViewer && window.__rbViewer.ready');
    const restoredTimingPrefs = await evaluate(
      cdp,
      sessionId,
      `(() => ({
        offsetInput: document.getElementById('audioOffset').value,
        storedOffset: localStorage.getItem('recollectbeat.audioOffsetMs'),
        showTiming: document.getElementById('showTiming').checked,
        storedShowTiming: localStorage.getItem('recollectbeat.showTiming'),
      }))()`,
    );
    assert.deepEqual(restoredTimingPrefs, {
      offsetInput: '300',
      storedOffset: '300',
      showTiming: false,
      storedShowTiming: 'false',
    });

    const offsetControls = await evaluate(
      cdp,
      sessionId,
      `(() => {
        const input = document.getElementById('audioOffset');
        input.value = '-9999';
        input.dispatchEvent(new Event('change', { bubbles: true }));
        const clampedInput = input.value;
        const clampedStored = localStorage.getItem('recollectbeat.audioOffsetMs');
        input.value = '50';
        input.dispatchEvent(new Event('change', { bubbles: true }));
        const stored50 = localStorage.getItem('recollectbeat.audioOffsetMs');
        document.getElementById('audioOffsetReset').click();
        const resetInput = input.value;
        const resetStored = localStorage.getItem('recollectbeat.audioOffsetMs');
        const show = document.getElementById('showTiming');
        show.checked = true;
        show.dispatchEvent(new Event('change', { bubbles: true }));
        const showStored = localStorage.getItem('recollectbeat.showTiming');
        return { clampedInput, clampedStored, stored50, resetInput, resetStored, showStored };
      })()`,
    );
    assert.deepEqual(offsetControls, {
      clampedInput: '-300',
      clampedStored: '-300',
      stored50: '50',
      resetInput: '0',
      resetStored: '0',
      showStored: 'true',
    });

    // Direct chart without song audio: empty before play, no_audio afterwards and no Apply.
    await cdp.send(
      'Page.navigate',
      { url: `${base}?chart=synthetic.json&mode=game` },
      sessionId,
    );
    await waitFor(
      cdp,
      sessionId,
      `window.__rbViewer && window.__rbViewer.ready && window.__rbViewer.loaded().loaded && window.__rbViewer.state().options.mode === 'game'`,
    );
    const noAudioBefore = await evaluate(
      cdp,
      sessionId,
      `({
        runStarted: window.__rbViewer.transport().runStarted,
        calibration: window.__rbViewer.calibration(),
        status: document.getElementById('timingCalibrationStatus').textContent,
        suggestionHidden: document.getElementById('timingCalibrationSuggestion').classList.contains('hidden'),
        applyHidden: document.getElementById('timingApplyOffset').classList.contains('hidden'),
        bodyHidden: document.getElementById('timingCalibrationBody').classList.contains('hidden'),
        hudHidden: document.getElementById('hudTiming').classList.contains('hidden'),
      })`,
    );
    assert.equal(noAudioBefore.runStarted, false);
    assert.equal(noAudioBefore.calibration, null);
    assert.equal(noAudioBefore.status, '开始手动游玩后显示本局偏差统计与校准建议');
    assert.equal(noAudioBefore.suggestionHidden, true);
    assert.equal(noAudioBefore.applyHidden, true);
    assert.equal(noAudioBefore.bodyHidden, false);
    assert.equal(noAudioBefore.hudHidden, true);

    const noAudioPlayed = await evaluate(
      cdp,
      sessionId,
      `(async () => {
        await window.__rbViewer.play();
        await new Promise((resolve) => setTimeout(resolve, 120));
        return {
          transport: window.__rbViewer.transport(),
          run: window.__rbViewer.timingRun(),
          calibration: window.__rbViewer.calibration(),
          suggestion: document.getElementById('timingCalibrationSuggestion').textContent,
          suggestionHidden: document.getElementById('timingCalibrationSuggestion').classList.contains('hidden'),
          applyHidden: document.getElementById('timingApplyOffset').classList.contains('hidden'),
          hudHidden: document.getElementById('hudTiming').classList.contains('hidden'),
          status: document.getElementById('timingCalibrationStatus').textContent,
        };
      })()`,
    );
    assert.equal(noAudioPlayed.transport.playing, true);
    assert.equal(noAudioPlayed.transport.runStarted, true);
    assert.equal(noAudioPlayed.transport.audioDriven, false);
    assert.equal(noAudioPlayed.run.audioDriven, false);
    assert.equal(noAudioPlayed.calibration.status, 'no_audio');
    assert.equal(Object.hasOwn(noAudioPlayed.calibration, 'delta_ms'), false);
    assert.equal(noAudioPlayed.suggestion, '曲目音频不可用或未参与时钟，无法校准音频偏移');
    assert.equal(noAudioPlayed.suggestionHidden, false);
    assert.equal(noAudioPlayed.applyHidden, true);
    assert.equal(noAudioPlayed.hudHidden, false);

    results.timing = { restoredTimingPrefs, offsetControls, noAudioBefore, noAudioPlayed };

    if (testLibrary.hasAudio) {
      await cdp.send(
        'Page.navigate',
        { url: `${base}?chart=synthetic.json&paused=1&mode=game` },
        sessionId,
      );
      await waitFor(
        cdp,
        sessionId,
        `window.__rbViewer && window.__rbViewer.ready && window.__rbViewer.loaded().loaded && window.__rbViewer.state().options.mode === 'game'`,
      );
      const pendingLoad = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const pending = window.__rbViewer.loadSong('synthetic', 'h');
          const during = window.__rbViewer.transport();
          const disabled = document.getElementById('playPause').disabled;
          const playRequest = window.__rbViewer.play();
          const playingDuring = window.__rbViewer.transport().playing;
          const loaded = await pending;
          await playRequest;
          const after = window.__rbViewer.transport();
          const audio = window.__rbViewer.audio();
          return {
            duringAudioPending: during.audioPending,
            disabled,
            playingDuring,
            afterAudioPending: after.audioPending,
            loaded: Boolean(loaded),
            audioKind: audio.kind,
            hasDuration: audio.duration > 0,
          };
        })()`,
      );
      assert.deepEqual(pendingLoad, {
        duringAudioPending: true,
        disabled: true,
        playingDuring: false,
        afterAudioPending: false,
        loaded: true,
        audioKind: 'song',
        hasDuration: true,
      });

      const concurrentLoads = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const p1 = window.__rbViewer.loadSong('synthetic', 'h');
          const p2 = window.__rbViewer.loadSong('synthetic', 'h');
          const pendingNow = window.__rbViewer.transport().audioPending;
          const disabledNow = document.getElementById('playPause').disabled;
          const playRequest = window.__rbViewer.play();
          const playingNow = window.__rbViewer.transport().playing;
          await playRequest;
          const results = await Promise.all([p1, p2]);
          let ready = false;
          for (let i = 0; i < 200; i += 1) {
            if (!window.__rbViewer.transport().audioPending) {
              ready = true;
              break;
            }
            await new Promise((resolve) => setTimeout(resolve, 10));
          }
          return {
            pendingNow,
            disabledNow,
            playingNow,
            anyLoaded: results.some(Boolean),
            pendingAfter: window.__rbViewer.transport().audioPending,
            ready,
            audioKind: window.__rbViewer.audio().kind,
            audioOk: window.__rbViewer.audio().ok,
            loaded: window.__rbViewer.loaded().loaded,
          };
        })()`,
      );
      assert.equal(concurrentLoads.pendingNow, true);
      assert.equal(concurrentLoads.disabledNow, true);
      assert.equal(concurrentLoads.playingNow, false);
      assert.equal(concurrentLoads.anyLoaded, true);
      assert.equal(concurrentLoads.pendingAfter, false);
      assert.equal(concurrentLoads.ready, true);
      assert.equal(concurrentLoads.audioKind, 'song');
      assert.equal(concurrentLoads.audioOk, true);
      assert.equal(concurrentLoads.loaded, true);

      const localPreempt = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const text = await (await fetch('/api/chart?path=synthetic.json')).text();
          const pending = window.__rbViewer.loadSong('synthetic', 'h');
          const pendingDuring = window.__rbViewer.transport().audioPending;
          const localPromise = window.__rbViewer.loadChartText(text, 'local.json');
          const pendingAfterLocalStart = window.__rbViewer.transport().audioPending;
          const localLoaded = await localPromise;
          const loadedAfterLocal = window.__rbViewer.loaded();
          const songResult = await pending;
          await new Promise((resolve) => setTimeout(resolve, 80));
          const afterPending = window.__rbViewer.transport();
          const audioState = window.__rbViewer.audio();
          return {
            pendingDuring,
            pendingAfterLocalStart,
            localLoaded: Boolean(localLoaded),
            localName: loadedAfterLocal.name,
            songResult: songResult === null ? null : Boolean(songResult),
            afterPending: afterPending.audioPending,
            afterPlaying: afterPending.playing,
            audioKind: audioState.kind,
          };
        })()`,
      );
      assert.equal(localPreempt.pendingDuring, true);
      assert.equal(localPreempt.pendingAfterLocalStart, false);
      assert.equal(localPreempt.localLoaded, true);
      assert.equal(localPreempt.localName, 'local.json');
      assert.equal(localPreempt.songResult, null, 'stale loadSong is superseded by local chart');
      assert.equal(localPreempt.afterPending, false);
      assert.equal(localPreempt.afterPlaying, false);
      assert.equal(localPreempt.audioKind, null);

      const cancelPending = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const toggle = document.getElementById('useSongAudio');
          toggle.checked = false;
          toggle.dispatchEvent(new Event('change', { bubbles: true }));
          toggle.checked = true;
          toggle.dispatchEvent(new Event('change', { bubbles: true }));
          const during = window.__rbViewer.transport().audioPending;
          const disabledDuring = document.getElementById('playPause').disabled;
          toggle.checked = false;
          toggle.dispatchEvent(new Event('change', { bubbles: true }));
          const afterOff = window.__rbViewer.transport().audioPending;
          const disabledAfterOff = document.getElementById('playPause').disabled;
          await new Promise((resolve) => setTimeout(resolve, 100));
          return {
            during,
            disabledDuring,
            afterOff,
            disabledAfterOff,
            settledPending: window.__rbViewer.transport().audioPending,
            settledKind: window.__rbViewer.audio().kind,
          };
        })()`,
      );
      assert.deepEqual(cancelPending, {
        during: true,
        disabledDuring: true,
        afterOff: false,
        disabledAfterOff: false,
        settledPending: false,
        settledKind: null,
      });

      const enablePending = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const songAudio = document.getElementById('useSongAudio');
          songAudio.checked = false;
          songAudio.dispatchEvent(new Event('change', { bubbles: true }));
          const clearedKind = window.__rbViewer.audio().kind;
          songAudio.checked = true;
          songAudio.dispatchEvent(new Event('change', { bubbles: true }));
          const during = window.__rbViewer.transport();
          const disabled = document.getElementById('playPause').disabled;
          const playRequest = window.__rbViewer.play();
          const playingDuring = window.__rbViewer.transport().playing;
          await playRequest;
          let ready = false;
          for (let i = 0; i < 200; i += 1) {
            const transport = window.__rbViewer.transport();
            const audioState = window.__rbViewer.audio();
            if (!transport.audioPending && audioState.ok && audioState.kind === 'song') {
              ready = true;
              break;
            }
            await new Promise((resolve) => setTimeout(resolve, 10));
          }
          return {
            clearedKind,
            duringAudioPending: during.audioPending,
            disabled,
            playingDuring,
            ready,
            afterAudioPending: window.__rbViewer.transport().audioPending,
            audioKind: window.__rbViewer.audio().kind,
          };
        })()`,
      );
      assert.deepEqual(enablePending, {
        clearedKind: null,
        duringAudioPending: true,
        disabled: true,
        playingDuring: false,
        ready: true,
        afterAudioPending: false,
        audioKind: 'song',
      });

      const pendingOwners = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const proto = (window.AudioContext || window.webkitAudioContext).prototype;
          const original = proto.decodeAudioData;
          const deferred = [];
          let intercept = true;
          proto.decodeAudioData = function (...args) {
            if (!intercept) return original.apply(this, args);
            return new Promise((resolve, reject) => {
              deferred.push(() => original.apply(this, args).then(resolve, reject));
            });
          };
          try {
            const toggle = document.getElementById('useSongAudio');
            const pending = window.__rbViewer.loadSong('synthetic', 'h');
            toggle.checked = false;
            toggle.dispatchEvent(new Event('change', { bubbles: true }));
            toggle.checked = true;
            toggle.dispatchEvent(new Event('change', { bubbles: true }));
            const deadline = Date.now() + 2000;
            while (deferred.length < 2 && Date.now() < deadline) {
              await new Promise((resolve) => setTimeout(resolve, 10));
            }
            const queued = deferred.length;
            if (deferred.length > 0) {
              deferred.shift()();
              await new Promise((resolve) => setTimeout(resolve, 40));
            }
            const transport = window.__rbViewer.transport();
            const disabled = document.getElementById('playPause').disabled;
            const playRequest = window.__rbViewer.play();
            const playing = window.__rbViewer.transport().playing;
            await playRequest;
            while (deferred.length > 0) deferred.shift()();
            await pending;
            let settled = false;
            for (let i = 0; i < 200; i += 1) {
              if (!window.__rbViewer.transport().audioPending) {
                settled = true;
                break;
              }
              await new Promise((resolve) => setTimeout(resolve, 10));
            }
            return {
              queued,
              pendingAfterFirst: transport.audioPending,
              disabledAfterFirst: disabled,
              playingAfterFirst: playing,
              settled,
              finalPending: window.__rbViewer.transport().audioPending,
              audioKind: window.__rbViewer.audio().kind,
            };
          } finally {
            intercept = false;
            proto.decodeAudioData = original;
          }
        })()`,
      );
      assert.deepEqual(pendingOwners, {
        queued: 2,
        pendingAfterFirst: true,
        disabledAfterFirst: true,
        playingAfterFirst: false,
        settled: true,
        finalPending: false,
        audioKind: 'song',
      });

      const audioPlayed = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          await window.__rbViewer.play();
          await new Promise((resolve) => setTimeout(resolve, 120));
          return {
            transport: window.__rbViewer.transport(),
            run: window.__rbViewer.timingRun(),
            calibration: window.__rbViewer.calibration(),
            suggestion: document.getElementById('timingCalibrationSuggestion').textContent,
            status: document.getElementById('timingCalibrationStatus').textContent,
            applyHidden: document.getElementById('timingApplyOffset').classList.contains('hidden'),
          };
        })()`,
      );
      assert.equal(audioPlayed.transport.playing, true);
      assert.equal(audioPlayed.transport.audioDriven, true);
      assert.equal(audioPlayed.run.audioDriven, true);
      assert.equal(audioPlayed.calibration.status, 'insufficient');
      assert.notEqual(audioPlayed.status, '开始手动游玩后显示本局偏差统计与校准建议');
      assert.equal(audioPlayed.applyHidden, true);

      const showTimingLive = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const show = document.getElementById('showTiming');
          show.checked = false;
          show.dispatchEvent(new Event('change', { bubbles: true }));
          await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          const off = {
            hud: document.getElementById('hudTiming').classList.contains('hidden'),
            body: document.getElementById('timingCalibrationBody').classList.contains('hidden'),
            stored: localStorage.getItem('recollectbeat.showTiming'),
          };
          show.checked = true;
          show.dispatchEvent(new Event('change', { bubbles: true }));
          await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          const on = {
            hud: document.getElementById('hudTiming').classList.contains('hidden'),
            body: document.getElementById('timingCalibrationBody').classList.contains('hidden'),
            stored: localStorage.getItem('recollectbeat.showTiming'),
          };
          return { off, on };
        })()`,
      );
      assert.deepEqual(showTimingLive, {
        off: { hud: true, body: true, stored: 'false' },
        on: { hud: false, body: false, stored: 'true' },
      });

      const runControls = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
          await wait(120);
          window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Home' }));
          await wait(60);
          const afterHome = {
            transport: window.__rbViewer.transport(),
            run: window.__rbViewer.timingRun(),
            calibration: window.__rbViewer.calibration(),
            samples: window.__rbViewer.state().game.timing.samples,
          };
          document.getElementById('restart').click();
          await wait(60);
          const afterRestart = {
            transport: window.__rbViewer.transport(),
            run: window.__rbViewer.timingRun(),
            calibration: window.__rbViewer.calibration(),
            samples: window.__rbViewer.state().game.timing.samples,
          };
          window.__rbViewer.setSpeed(1.5);
          await wait(60);
          const afterSpeed = {
            run: window.__rbViewer.timingRun(),
            calibration: window.__rbViewer.calibration(),
          };
          window.__rbViewer.setSpeed(1);
          const offset = document.getElementById('audioOffset');
          offset.value = '40';
          offset.dispatchEvent(new Event('change', { bubbles: true }));
          await wait(30);
          const afterOffsetLive = {
            calibration: window.__rbViewer.calibration(),
            applyHidden: document.getElementById('timingApplyOffset').classList.contains('hidden'),
          };
          document.getElementById('restart').click();
          await wait(60);
          const restartedWithOffset = {
            run: window.__rbViewer.timingRun(),
            calibration: window.__rbViewer.calibration(),
          };
          window.__rbViewer.pause();
          await wait(30);
          const pausedRun = window.__rbViewer.timingRun();
          await window.__rbViewer.play();
          await wait(30);
          const sameOffsetResume = {
            run: window.__rbViewer.timingRun(),
            calibration: window.__rbViewer.calibration(),
            playing: window.__rbViewer.transport().playing,
          };
          window.__rbViewer.pause();
          offset.value = '60';
          offset.dispatchEvent(new Event('change', { bubbles: true }));
          await wait(30);
          const afterPausedOffset = {
            run: window.__rbViewer.timingRun(),
            calibration: window.__rbViewer.calibration(),
          };
          await window.__rbViewer.play();
          await wait(30);
          const afterChangedOffsetResume = {
            run: window.__rbViewer.timingRun(),
            calibration: window.__rbViewer.calibration(),
          };
          window.__rbViewer.pause();
          return {
            afterHome,
            afterRestart,
            afterSpeed,
            afterOffsetLive,
            restartedWithOffset,
            pausedRun,
            sameOffsetResume,
            afterPausedOffset,
            afterChangedOffsetResume,
          };
        })()`,
      );
      for (const [label, result] of [
        ['home', runControls.afterHome],
        ['restart', runControls.afterRestart],
      ]) {
        assert.equal(result.transport.playing, true, `${label} keeps playing`);
        assert.equal(result.transport.runStarted, true, `${label} starts a new run`);
        assert.equal(result.transport.contaminated, false, `${label} is clean`);
        assert.equal(result.samples, 0, `${label} resets timing samples`);
        assert.equal(result.calibration.status, 'insufficient', `${label} is calibratable`);
      }
      assert.equal(runControls.afterSpeed.run.contaminated, false, 'speed changes are not contamination');
      assert.equal(runControls.afterSpeed.calibration.status, 'insufficient');
      assert.equal(runControls.afterOffsetLive.calibration.status, 'mixed_offset');
      assert.equal(runControls.afterOffsetLive.applyHidden, true);
      assert.equal(runControls.restartedWithOffset.run.runOffsetMs, 40);
      assert.equal(runControls.restartedWithOffset.run.contaminated, false);
      assert.equal(runControls.restartedWithOffset.calibration.status, 'insufficient');
      assert.equal(runControls.pausedRun.runStarted, true);
      assert.equal(runControls.pausedRun.contaminated, false);
      assert.equal(runControls.pausedRun.runOffsetMs, 40);
      assert.equal(runControls.sameOffsetResume.playing, true);
      assert.equal(runControls.sameOffsetResume.run.contaminated, false);
      assert.equal(runControls.sameOffsetResume.calibration.status, 'insufficient');
      assert.equal(runControls.afterPausedOffset.run.contaminated, true);
      assert.equal(runControls.afterPausedOffset.calibration.status, 'mixed_offset');
      assert.equal(runControls.afterChangedOffsetResume.run.contaminated, true);
      assert.equal(runControls.afterChangedOffsetResume.calibration.status, 'mixed_offset');

      const rebuiltTiming = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          window.__rbViewer.pause();
          await new Promise((resolve) => setTimeout(resolve, 30));
          const loaded = await window.__rbViewer.setOptions('0x6b04d9dc', 0, false, 'game');
          await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          return {
            loaded: Boolean(loaded),
            transport: window.__rbViewer.transport(),
            samples: window.__rbViewer.state().game.timing.samples,
            calibration: window.__rbViewer.calibration(),
            status: document.getElementById('timingCalibrationStatus').textContent,
            suggestionHidden: document.getElementById('timingCalibrationSuggestion').classList.contains('hidden'),
            applyHidden: document.getElementById('timingApplyOffset').classList.contains('hidden'),
          };
        })()`,
      );
      assert.equal(rebuiltTiming.loaded, true);
      assert.equal(rebuiltTiming.transport.runStarted, false);
      assert.equal(rebuiltTiming.samples, 0);
      assert.equal(rebuiltTiming.calibration, null);
      assert.equal(rebuiltTiming.status, '开始手动游玩后显示本局偏差统计与校准建议');
      assert.equal(rebuiltTiming.suggestionHidden, true);
      assert.equal(rebuiltTiming.applyHidden, true);

      const translatedTiming = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          const select = document.getElementById('language');
          select.value = 'en';
          select.dispatchEvent(new Event('change', { bubbles: true }));
          await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          const english = document.getElementById('timingCalibrationStatus').textContent;
          select.value = 'zh-CN';
          select.dispatchEvent(new Event('change', { bubbles: true }));
          await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          const chinese = document.getElementById('timingCalibrationStatus').textContent;
          return { english, chinese };
        })()`,
      );
      assert.equal(
        translatedTiming.english,
        'Play a run in Game mode to see timing stats and a calibration suggestion',
      );
      assert.equal(translatedTiming.chinese, '开始手动游玩后显示本局偏差统计与校准建议');

      const clearedTiming = await evaluate(
        cdp,
        sessionId,
        `(async () => {
          window.__rbViewer.clearChart();
          await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
          return {
            loaded: window.__rbViewer.loaded().loaded,
            status: document.getElementById('timingCalibrationStatus').textContent,
            suggestion: document.getElementById('timingCalibrationSuggestion').textContent,
            hudTiming: document.getElementById('hudTiming').textContent,
            bodyHidden: document.getElementById('timingCalibrationBody').classList.contains('hidden'),
            hudHidden: document.getElementById('hudTiming').classList.contains('hidden'),
          };
        })()`,
      );
      assert.equal(clearedTiming.loaded, false);
      assert.equal(clearedTiming.status, '');
      assert.equal(clearedTiming.suggestion, '');
      assert.equal(clearedTiming.hudTiming, '');
      assert.equal(clearedTiming.bodyHidden, true);
      assert.equal(clearedTiming.hudHidden, true);

      results.timing = {
        ...results.timing,
        pendingLoad,
        concurrentLoads,
        localPreempt,
        cancelPending,
        enablePending,
        audioPlayed,
        showTimingLive,
        runControls,
        rebuiltTiming,
        translatedTiming,
        clearedTiming,
      };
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
