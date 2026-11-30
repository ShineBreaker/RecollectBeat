import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { AudioEngine } from '../www/audio.mjs';

class FakeGain {
  constructor() {
    this.gain = { value: 0 };
    this.connections = [];
  }

  connect(node) {
    this.connections.push(node);
    return node;
  }
}

class FakeSource {
  constructor(context) {
    this.context = context;
    this.buffer = null;
    this.playbackRate = { value: 1 };
    this.connections = [];
    this.startCalls = [];
    this.stopCalls = 0;
    this.onended = null;
  }

  connect(node) {
    this.connections.push(node);
    return node;
  }

  start(...args) {
    this.startCalls.push(args);
  }

  stop() {
    this.stopCalls += 1;
  }

  disconnect() {}
}

class FakeContext {
  constructor() {
    this.state = 'running';
    this.currentTime = 10;
    this.destination = { type: 'destination' };
    this.sources = [];
    this.gains = [];
  }

  createGain() {
    const gain = new FakeGain();
    this.gains.push(gain);
    return gain;
  }

  createBufferSource() {
    const source = new FakeSource(this);
    this.sources.push(source);
    return source;
  }

  decodeAudioData(data) {
    return Promise.resolve({ duration: data.duration ?? data.byteLength ?? 3, data });
  }

  resume() {
    this.state = 'running';
    return Promise.resolve();
  }
}

function file(name, duration = 3) {
  return {
    name,
    arrayBuffer: async () => ({ duration, byteLength: duration }),
  };
}

function resources() {
  const reads = [];
  return {
    reads,
    async audioData(song) {
      reads.push(['audio', song.id]);
      return { url: `/audio/${song.id}.ogg`, data: { duration: 4, byteLength: 4 } };
    },
    async sfxData(name) {
      reads.push(['sfx', name]);
      return { duration: 0.1, byteLength: 1 };
    },
  };
}

async function playbackLifecycle() {
  const sourceResources = resources();
  const engine = new AudioEngine(sourceResources, () => FakeContext);
  const errors = [];
  await engine.loadFile(file('preview.ogg'), {
    time: 1,
    speed: 1.5,
    playing: false,
    onReadError: (error) => errors.push(['read', error]),
    onDecodeError: (label, error) => errors.push(['decode', label, error]),
  });
  assert.equal(errors.length, 0);
  assert.deepEqual(engine.snapshot(true, false), {
    kind: 'file',
    src: null,
    ok: true,
    pending: false,
    playing: false,
    duration: 3,
    startOffset: 1,
    context: 'running',
    contextTime: 10,
    sfxSet: 'default1',
    sfxLoaded: 0,
    sfxPlayed: 0,
    useSongAudio: true,
    useSfx: false,
  });

  engine.setOffset(0.25);
  engine.startAt(1, 2);
  assert.equal(engine.isPlaying(), true);
  assert.deepEqual(engine.context.sources[0].startCalls, [[0, 0.75]]);
  engine.context.currentTime = 10.5;
  assert.equal(engine.clockTime(0, 2), 2);

  engine.stopSource();
  assert.equal(engine.isPlaying(), false);
  engine.seek(2, false, 1);
  assert.equal(engine.snapshot(false, false).startOffset, 1.75);
  engine.startAt(-1, 1);
  assert.equal(engine.isPending(), true);
  engine.startAt(0.5, 1);
  assert.equal(engine.isPending(), false);
  assert.equal(engine.context.sources.at(-1).startCalls[0][1], 0.25);
}

async function songAndStaleFileRequests() {
  const deferred = [];
  const engine = new AudioEngine(
    {
      audioData: async () => ({ url: '/song.ogg', data: { duration: 4, byteLength: 4 } }),
      sfxData: async () => ({ duration: 0.1, byteLength: 1 }),
    },
    () => FakeContext,
  );
  const first = {
    name: 'first.ogg',
    arrayBuffer: () => new Promise((resolve) => deferred.push(resolve)),
  };
  const second = file('second.ogg', 5);
  const firstLoad = engine.loadFile(first, {
    time: 0,
    speed: 1,
    playing: false,
    onReadError() {},
    onDecodeError() {},
  });
  await engine.loadFile(second, {
    time: 0,
    speed: 1,
    playing: false,
    onReadError() {},
    onDecodeError() {},
  });
  deferred[0]({ duration: 2, byteLength: 2 });
  await firstLoad;
  assert.equal(engine.snapshot(false, false).duration, 5);
  await engine.loadSong({ id: 'song-1' }, {
    time: 0,
    speed: 1,
    playing: false,
    onReadError() {},
    onDecodeError() {},
  });
  assert.equal(engine.snapshot(false, false).kind, 'song');
  assert.equal(engine.snapshot(false, false).src, '/song.ogg');
}

async function sfxLifecycle() {
  const sourceResources = resources();
  const engine = new AudioEngine(sourceResources, () => FakeContext);
  await engine.loadSfxSet('arcade', {
    just: 'just.ogg',
    great: 'great.ogg',
    rival: 'rival.ogg',
  });
  assert.equal(engine.sfxSetName(), 'arcade');
  assert.equal(engine.sfxCount(), 3);
  assert.deepEqual(sourceResources.reads, [
    ['sfx', 'just.ogg'],
    ['sfx', 'great.ogg'],
    ['sfx', 'rival.ogg'],
  ]);
  engine.playEvent([0, 0, 0, 'hit', 0], true);
  engine.playEvent([0, 1, 0, 'hit', 1], true);
  engine.playEvent([0, 0, 0, 'point-keep', 0], true);
  engine.playEvent([0, 0, 0, 'hit', 0], false);
  assert.equal(engine.sfxPlayedCount(), 3);
  assert.equal(engine.snapshot(false, true).sfxPlayed, 3);

  engine.clearSfx();
  assert.equal(engine.sfxCount(), 0);
}

function architectureBoundary() {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const main = fs.readFileSync(path.join(root, 'www', 'main.js'), 'utf8');
  for (const field of [
    'audioBuffer',
    'audioSource',
    'audioCtx',
    'masterGain',
    'sfxBuffers',
    'sfxToken',
    'sfxLoading',
  ]) {
    assert.equal(main.includes(field), false, `main.js must not own ${field}`);
  }
  assert.equal(main.includes("from './audio.mjs'"), true);
}

await playbackLifecycle();
await songAndStaleFileRequests();
await sfxLifecycle();
architectureBoundary();
console.log('audio engine tests passed');
