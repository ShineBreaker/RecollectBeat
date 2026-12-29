import assert from 'node:assert/strict';
import { AudioEngine } from '../www/audio.mjs';
import { TempoMap } from '../www/mods.mjs';
import {
  EVENT_KIND,
  PACKED_EVENTS_HEADER,
  PACKED_EVENT_STRIDE,
} from '../www/viewer.mjs';

function packedSfx(rows, total = rows.length) {
  const packed = new Float64Array(PACKED_EVENTS_HEADER + rows.length * PACKED_EVENT_STRIDE);
  packed[0] = total;
  packed[1] = rows.length;
  rows.forEach((row, index) => {
    const values = row.length >= PACKED_EVENT_STRIDE ? row : [...row, 1];
    packed.set(values, PACKED_EVENTS_HEADER + index * PACKED_EVENT_STRIDE);
  });
  return packed;
}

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
  constructor(options) {
    this.options = options;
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

{
  const engine = new AudioEngine({}, () => FakeContext);
  engine.skinCues = await engine.decodeCues(new Map([
    ['countdown', { blob: new Blob(['ab']), align: 'end_at_song_start', offset_ms: 125, gain: 0.6 }],
    ['hit_just', { blob: new Blob(['x']), gain: 0.25 }],
  ]));
  engine.resetSfxSchedule(-6, true, 2);
  const [voice] = engine.context.sources;
  assert.deepEqual(voice.startCalls, [[11.125, 0]]);
  assert.equal(voice.connections[0].gain.value, 0.6);
  engine.resetSfxSchedule(-1, true, 1);
  assert.equal(voice.stopCalls, 1);
  assert.deepEqual(engine.context.sources[1].startCalls, [[10, 0.875]]);
  engine.playEvents(packedSfx([[0, 0, 0, EVENT_KIND.hit, 0, 0, 0, 1]]), true);
  assert.equal(engine.context.sources[2].connections[0].gain.value, 0.25);
}

class FakeBuffer {
  constructor(channels, sampleRate) {
    this.channels = channels;
    this.numberOfChannels = channels.length;
    this.sampleRate = sampleRate;
  }

  get length() {
    return this.channels[0]?.length ?? 0;
  }

  get duration() {
    return this.length / this.sampleRate;
  }

  getChannelData(channel) {
    return this.channels[channel];
  }

  copyToChannel(data, channel) {
    this.channels[channel].set(data);
  }
}

class TempoFakeContext extends FakeContext {
  decodeAudioData(data) {
    const sampleRate = 8000;
    const frames = Math.max(1, Math.round((data.duration ?? 2) * sampleRate));
    const left = new Float32Array(frames);
    const right = new Float32Array(frames);
    for (let frame = 0; frame < frames; frame += 1) {
      const sample = Math.sin((Math.PI * 2 * 440 * frame) / sampleRate);
      left[frame] = sample;
      right[frame] = sample;
    }
    return Promise.resolve(new FakeBuffer([left, right], sampleRate));
  }

  createBuffer(channelCount, length, sampleRate) {
    const channels = Array.from({ length: channelCount }, () => new Float32Array(length));
    return new FakeBuffer(channels, sampleRate);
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
  assert.deepEqual(engine.context.options, { latencyHint: 'interactive' });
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

  engine.setUserOffset(0.25);
  engine.startAt(1, 2);
  assert.equal(engine.isPlaying(), true);
  assert.deepEqual(engine.context.sources[0].startCalls, [[10, 1.25]]);
  engine.context.currentTime = 10.5;
  assert.equal(engine.clockTime(0, 2), 2);

  engine.stopSource();
  assert.equal(engine.isPlaying(), false);
  engine.seek(2, false, 1);
  assert.equal(engine.snapshot(false, false).startOffset, 2.25);
  assert.equal(engine.startAt(-1, 1), true);
  assert.equal(engine.isPending(), true);
  const scheduled = engine.context.sources.at(-1);
  assert.deepEqual(scheduled.startCalls, [[11.25, 0]]);
  assert.equal(engine.clockTime(0, 1), -1);
  engine.context.currentTime = 11.8;
  assert.equal(engine.isPending(), false);
  assert.ok(Math.abs(engine.clockTime(0, 1) - 0.3) < 1e-9);
  assert.equal(engine.startAt(0.5, 1), true);
  assert.equal(scheduled.stopCalls, 1);
  assert.equal(engine.isPending(), false);
  assert.equal(engine.context.sources.at(-1).startCalls[0][1], 0.75);
  engine.context.currentTime = 12;
  engine.setUserOffset(-0.25);
  engine.seek(-1.25, true, 2);
  const fast = engine.context.sources.at(-1);
  assert.deepEqual(fast.startCalls, [[12.75, 0]]);
  assert.equal(engine.clockTime(0, 2), -1.25);
  engine.seek(-0.5, false, 1);
  assert.equal(fast.stopCalls, 1);
  assert.equal(engine.isPending(), false);
  assert.equal(engine.startAt(4, 1), false);
  assert.equal(engine.isPlaying(), false);
  await engine.loadFile(file('late.ogg', 3), {
    getPlayback: () => ({ time: -0.75, speed: 0.5, playing: true }),
  });
  assert.deepEqual(engine.context.sources.at(-1).startCalls, [[14, 0]]);
  engine.clear();
  assert.equal(engine.isPending(), false);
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
  const [local, rival, point] = engine.context.sources.slice(-3);
  assert.equal(local.connections[0], point.connections[0]);
  assert.equal(local.connections[0].gain.value, 0.75);
  assert.equal(rival.connections[0].gain.value, 0.45);
  assert.deepEqual(local.connections[0].connections, [engine.masterGain]);
  assert.equal(engine.snapshot(false, true).sfxPlayed, 3);

  engine.clearSfx();
  assert.equal(engine.sfxCount(), 0);
}

async function batchSfx() {
  const engine = new AudioEngine(resources(), () => FakeContext);
  await engine.loadSfxSet('arcade', {
    just: 'just.ogg',
    great: 'great.ogg',
    rival: 'rival.ogg',
  });

  let sources = engine.context.sources.length;
  assert.equal(engine.playEvents(packedSfx([
    [10, 0, 0, EVENT_KIND.hit, 0, 0, 0],
    [10, 0, 1, EVENT_KIND.hit, 0, 0, 0],
  ]), true), 2);
  assert.equal(engine.context.sources.length - sources, 1, 'same frame/player/key is one source');
  assert.equal(engine.sfxPlayedCount(), 1);
  assert.deepEqual(engine.context.sources.at(-1).startCalls, [[]], 'batch sources start immediately');

  sources = engine.context.sources.length;
  assert.equal(engine.playEvents(packedSfx([
    [20, 0, 2, EVENT_KIND.hit, 0, 0, 0],
    [21, 0, 3, EVENT_KIND.hit, 0, 0, 0],
  ]), true), 2);
  assert.equal(engine.context.sources.length - sources, 2, 'different frames stay separate');

  sources = engine.context.sources.length;
  assert.equal(engine.playEvents(packedSfx([
    [30, 0, 4, EVENT_KIND.hit, 0, 0, 0],
    [30, 1, 5, EVENT_KIND.hit, 0, 0, 0],
    [30, 0, 6, EVENT_KIND.hit, 1, 0, 0],
  ]), true), 3);
  assert.equal(
    engine.context.sources.length - sources,
    3,
    'different players or sound keys stay separate',
  );

  sources = engine.context.sources.length;
  assert.equal(engine.playEvents(packedSfx([
    [31, 0, 5, EVENT_KIND.hit, 0, 0, 0],
    [31, 0, 6, EVENT_KIND.pointKeep, 0, 0, 0],
  ]), true), 2);
  assert.equal(
    engine.context.sources.length - sources,
    1,
    'a local hit and point keep share one voice',
  );

  sources = engine.context.sources.length;
  assert.equal(engine.playEvents(packedSfx([
    [32, 1, 6, EVENT_KIND.hit, 0, 0, 0],
    [32, 1, 7, EVENT_KIND.pointKeep, 0, 0, 0],
  ]), true), 2);
  assert.equal(
    engine.context.sources.length - sources,
    2,
    'rival hit and point keep voices stay distinct',
  );

  sources = engine.context.sources.length;
  assert.equal(engine.playEvents(packedSfx([
    [35, 0, 6, EVENT_KIND.hit, 0, 0, 0, 0],
    [35, 1, 7, EVENT_KIND.hit, 0, 0, 0, 0],
  ]), true), 2);
  assert.equal(
    engine.context.sources.length,
    sources,
    'Rust-flagged inaudible events create no source',
  );

  sources = engine.context.sources.length;
  const played = engine.sfxPlayedCount();
  assert.equal(engine.playEvents(packedSfx([
    [40, 0, 7, EVENT_KIND.hit, 0, 0, 0],
    [40, 0, 8, EVENT_KIND.hit, 0, 0, 0],
  ], 17), false), 17);
  assert.equal(engine.context.sources.length, sources, 'disabled SFX creates no sources');
  assert.equal(engine.sfxPlayedCount(), played, 'disabled SFX does not count a playback');
}

async function scheduledSfx() {
  const engine = new AudioEngine(resources(), () => FakeContext);
  await engine.loadSfxSet('arcade', {
    just: 'just.ogg',
    great: 'great.ogg',
    rival: 'rival.ogg',
  });

  // Frame 0 = 0s, 30 = 0.5s, 60 = 1s. AutoPlay pre-schedules both halves.
  engine.setSfxSchedule(Float64Array.from([
    3,
    0, 0, 0, 1,
    30, 1, 0, 1,
    60, 0, 0, 1,
  ]), 'auto');
  assert.equal(engine.automaticSfxOnly(), true);
  engine.context.currentTime = 10;

  let sources = engine.context.sources.length;
  engine.pumpSfxSchedule(0, 1, true);
  assert.equal(engine.context.sources.length - sources, 1, 'only the lookahead window is queued');
  assert.deepEqual(engine.context.sources.at(-1).startCalls, [[]], 'a due event starts now');

  engine.pumpSfxSchedule(0.4, 1, true);
  assert.equal(engine.context.sources.length - sources, 2);
  assert.deepEqual(engine.context.sources.at(-1).startCalls, [[10.1]], 'future event uses start(when)');
  assert.equal(engine.scheduledSources.size, 1);

  sources = engine.context.sources.length;
  assert.equal(engine.playEvents(packedSfx([
    [70, 0, 0, EVENT_KIND.hit, 0, 0, 0],
    [70, 1, 1, EVENT_KIND.hit, 0, 0, 0],
  ]), true), 2);
  assert.equal(engine.context.sources.length, sources, 'AutoPlay logs yield to the pre-schedule');

  engine.setSfxSchedule(null);
  engine.setSfxSchedule(Float64Array.from([1, 600, 1, 0, 1]), 'game');
  sources = engine.context.sources.length;
  engine.playEvents(packedSfx([
    [80, 0, 2, EVENT_KIND.hit, 0, 0, 0, 1],
    [80, 1, 3, EVENT_KIND.hit, 0, 0, 0, 0],
  ]), true);
  assert.equal(
    engine.context.sources.length - sources,
    1,
    'manual local touch plays while a Rust-silenced scheduled rival source stays quiet',
  );
  assert.equal(engine.context.sources.at(-1).connections[0].gain.value, 0.75);

  sources = engine.context.sources.length;
  engine.playEvents(packedSfx([
    [85, 1, 4, EVENT_KIND.hit, 0, 0, 0, 1],
  ]), true);
  assert.equal(
    engine.context.sources.length - sources,
    1,
    'manual rival reflections flagged audible by Rust play immediately',
  );
  assert.equal(engine.context.sources.at(-1).connections[0].gain.value, 0.45);
  assert.equal(
    engine.context.sources.at(-1).buffer,
    engine.sfxBuffers.get('rival'),
    'a rival reflection hit uses the rival voice',
  );

  sources = engine.context.sources.length;
  engine.playEvent([86, 1, 5, 'hit', 0, 0, 0, 0], true);
  engine.playEvent([86, 1, 6, 'hit', 0, 0, 0, 1], true);
  assert.equal(
    engine.context.sources.length - sources,
    1,
    'the single-event path honors the Rust sfx flag in manual play',
  );
  assert.equal(engine.context.sources.at(-1).connections[0].gain.value, 0.45);

  sources = engine.context.sources.length;
  engine.pumpSfxSchedule(0.5, 1, false);
  assert.equal(engine.context.sources.length, sources, 'paused transport queues nothing');

  engine.resetSfxSchedule(5, true, 1);
  assert.equal(engine.scheduledSources.size, 0, 'seek cancels queued sources');
  assert.equal(engine.context.sources.length, sources, 'seek does not replay past events');

  engine.setSfxSchedule(Float64Array.from([1, 6, 0, 0, 1]), 'auto');
  engine.context.state = 'suspended';
  engine.resetSfxSchedule(0, false, 1);
  sources = engine.context.sources.length;
  engine.pumpSfxSchedule(0, 1, true);
  assert.equal(engine.context.sources.length, sources, 'a suspended clock queues nothing');
  engine.context.state = 'running';
  engine.pumpSfxSchedule(0, 1, true);
  assert.equal(engine.context.sources.length - sources, 1, 'the event survives until audio runs');

  engine.setSfxEnabled(false);
  engine.setSfxSchedule(Float64Array.from([1, 6, 0, 0, 1]), 'auto');
  engine.resetSfxSchedule(0, false, 1);
  sources = engine.context.sources.length;
  engine.pumpSfxSchedule(0, 1, true);
  assert.equal(engine.context.sources.length, sources, 'disabled SFX queues nothing');
  engine.setSfxEnabled(true);
  engine.pumpSfxSchedule(0, 1, true);
  assert.equal(engine.context.sources.length - sources, 1);

  const burst = [40];
  for (let index = 0; index < 40; index += 1) {
    burst.push(0, index % 2, (index % 2) * 3, 1);
  }
  engine.setSfxSchedule(Float64Array.from(burst), 'auto');
  engine.resetSfxSchedule(0, false, 1);
  sources = engine.context.sources.length;
  engine.pumpSfxSchedule(0, 1, true);
  assert.equal(engine.context.sources.length - sources, 40, 'one frame queues the full burst');
  engine.pumpSfxSchedule(0, 1, true);
  assert.equal(engine.context.sources.length - sources, 40, 'the burst is not queued twice');
  engine.setSfxSchedule(Float64Array.from([1, 30, 0, 0, 1]), 'auto');
  engine.resetSfxSchedule(0, false, 1);
  sources = engine.context.sources.length;
  engine.pumpSfxSchedule(0.75, 1, true);
  assert.equal(
    engine.context.sources.length - sources,
    1,
    'a late frame still starts an overdue event instead of dropping it',
  );

  engine.setSfxSchedule(Float64Array.from([1, 30, 0, 0, 1]), 'auto');
  engine.resetSfxSchedule(0, false, 1);
  engine.pumpSfxSchedule(0, 2, true);
  assert.deepEqual(engine.context.sources.at(-1).startCalls, [[10.25]], 'speed scales the deadline');

  assert.throws(
    () => engine.setSfxSchedule(Float64Array.from([2, 0, 0, 0, 1]), 'auto'),
    /invalid SFX schedule/,
  );
  assert.equal(engine.hasSfxSchedule(), false);
  assert.equal(engine.automaticSfxOnly(), false);
}

async function ensureRunningChecks() {
  const engine = new AudioEngine(resources(), () => FakeContext);
  assert.equal(await engine.ensureRunning(5), false, 'no context returns false');
  engine.ensureContext();
  assert.equal(await engine.ensureRunning(5), true, 'running context returns true immediately');

  engine.context.state = 'suspended';
  let releaseResume;
  engine.context.resume = () =>
    new Promise((resolve) => {
      releaseResume = () => {
        engine.context.state = 'running';
        resolve();
      };
    });
  let settled = false;
  const pending = engine.ensureRunning(1000).then((value) => {
    settled = true;
    return value;
  });
  await Promise.resolve();
  assert.equal(settled, false, 'waits for the resume promise');
  releaseResume();
  assert.equal(await pending, true);
  assert.equal(settled, true);

  engine.context.state = 'suspended';
  engine.context.resume = () => new Promise(() => {});
  assert.equal(await engine.ensureRunning(5), false, 'timeout returns false');

  engine.context.resume = () => Promise.reject(new Error('denied'));
  assert.equal(await engine.ensureRunning(5), false, 'rejected resume remains false');
}

async function resourceIdentityAndEvents() {
  const engine = new AudioEngine(resources(), () => FakeContext);
  const events = [];
  const errors = [];
  engine.subscribe(() => {
    throw new Error('listener boom');
  });
  engine.subscribe((event) => events.push(event));
  await engine.loadFile(file('a.ogg', 4), {
    time: 1,
    speed: 1,
    playing: false,
    onDecodeError: (label, error) => errors.push([label, error]),
  });
  assert.equal(errors.length, 0, 'listener errors never look like decode errors');
  assert.equal(engine.ok, true);
  const first = engine.resource();
  assert.deepEqual(first, {
    id: 1,
    kind: 'file',
    src: null,
    hasBuffer: true,
    duration: 4,
    endChartTime: 4,
  });
  const decoded = events.find((event) => event.type === 'buffer');
  assert.equal(decoded.reason, 'decoded');
  assert.equal(decoded.resource.id, 1);
  assert.equal(decoded.driving, false);
  assert.equal(engine.isDrivingClock(), false, 'a paused loaded buffer is not driving');

  engine.setUserOffset(0.25);
  assert.equal(engine.resource().endChartTime, 3.75);
  engine.setUserOffset(-0.5);
  assert.equal(engine.resource().endChartTime, 4.5);

  events.length = 0;
  assert.equal(engine.startAt(0, 1), true);
  const restart = events.find((event) => event.type === 'source' && event.reason === 'restart');
  assert.ok(restart, 'startAt emits a restart source event');
  assert.equal(restart.driving, true);
  assert.equal(engine.isDrivingClock(), true);

  const firstSource = engine.context.sources.at(-1);
  engine.stopSource();
  const stopped = events.find((event) => event.type === 'source' && event.reason === 'stopped');
  assert.ok(stopped, 'stopSource emits a stopped source event');
  assert.equal(stopped.driving, false);
  assert.equal(engine.isDrivingClock(), false);
  assert.equal(firstSource.onended, null, 'manual stop detaches onended');
  assert.equal(events.filter((event) => event.reason === 'natural').length, 0);

  events.length = 0;
  assert.equal(engine.startAt(0, 1), true);
  const naturalSource = engine.context.sources.at(-1);
  events.length = 0;
  naturalSource.onended();
  const natural = events.find((event) => event.type === 'source' && event.reason === 'natural');
  assert.ok(natural, 'natural onended emits a natural source event');
  assert.equal(natural.driving, false);
  assert.equal(engine.source, null);

  events.length = 0;
  engine.context.state = 'suspended';
  engine.context.onstatechange();
  assert.equal(engine.isDrivingClock(), false);
  const contextEvent = events.find((event) => event.type === 'context');
  assert.equal(contextEvent.reason, 'statechange');
  assert.equal(contextEvent.driving, false);
  engine.context.state = 'running';

  assert.equal(engine.startAt(0.5, 1), true);
  const replaced = engine.context.sources.at(-1);
  events.length = 0;
  assert.equal(engine.startAt(0.75, 1), true);
  const restarts = events.filter(
    (event) => event.type === 'source' && event.reason === 'restart',
  );
  assert.equal(restarts.length, 1, 'replacing a source emits one restart event');
  assert.equal(replaced.stopCalls, 1);
  engine.context.state = 'suspended';
  assert.equal(engine.isDrivingClock(), false, 'suspended context is not driving');

  events.length = 0;
  engine.clear();
  const cleared = events.at(-1);
  assert.equal(cleared.type, 'clear');
  assert.equal(cleared.driving, false);
  assert.equal(cleared.resource.hasBuffer, false);
  assert.equal(cleared.resource.id, 2);
  assert.equal(engine.resource().duration, null);
  assert.equal(engine.resource().endChartTime, null);
}

async function shortAndLongAudioEventSequences() {
  const engine = new AudioEngine(resources(), () => FakeContext);
  engine.setUserOffset(0.25);
  await engine.loadFile(file('short.ogg', 2), {
    time: 0,
    speed: 1,
    playing: false,
    onDecodeError() {},
  });
  const events = [];
  engine.subscribe((event) => events.push(event));
  assert.equal(engine.startAt(0, 1), true);
  const source = engine.context.sources.at(-1);
  assert.deepEqual(source.startCalls, [[10, 0.25]]);
  engine.context.currentTime = 11.75;
  // chart time at the natural audio end (audio duration - user offset = 1.75 s)
  assert.ok(Math.abs(engine.clockTime(0, 1) - 1.75) < 1e-9);
  source.onended();
  const natural = events.find((event) => event.type === 'source' && event.reason === 'natural');
  assert.equal(natural.resource.endChartTime, 1.75);

  // A longer audio track is stopped by the chart end through stopSource, not a natural end.
  const longEngine = new AudioEngine(resources(), () => FakeContext);
  await longEngine.loadFile(file('long.ogg', 10), {
    time: 0,
    speed: 1,
    playing: false,
    onDecodeError() {},
  });
  const longEvents = [];
  longEngine.subscribe((event) => longEvents.push(event));
  assert.equal(longEngine.startAt(0, 1), true);
  const longSource = longEngine.context.sources.at(-1);
  longEvents.length = 0;
  longEngine.stopSource();
  assert.equal(
    longEvents.filter((event) => event.type === 'source' && event.reason === 'natural').length,
    0,
  );
  assert.equal(
    longEvents.filter((event) => event.type === 'source' && event.reason === 'stopped').length,
    1,
  );
  assert.equal(longSource.onended, null);
}

async function muteAndTempo() {
  const engine = new AudioEngine(resources(), () => FakeContext);
  assert.equal(engine.songGain, null);
  await engine.loadFile(file('song.ogg', 3), {
    time: 0,
    speed: 1,
    playing: false,
    onDecodeError() {},
  });
  assert.ok(engine.songGain, 'ensureContext creates a dedicated song gain');
  assert.deepEqual(engine.songGain.connections, [engine.masterGain]);
  assert.equal(engine.songGain.gain.value, 1);
  assert.equal(engine.startAt(0, 1), true);
  const songSource = engine.context.sources.at(-1);
  assert.equal(songSource.connections[0], engine.songGain, 'song plays through songGain only');
  engine.setSongMuted(true);
  assert.equal(engine.songGain.gain.value, 0);
  await engine.loadSfxSet('arcade', {
    just: 'just.ogg',
    great: 'great.ogg',
    rival: 'rival.ogg',
  });
  engine.playEvent([0, 0, 0, 'hit', 0], true);
  const sfxSource = engine.context.sources.at(-1);
  assert.equal(sfxSource.connections[0].gain.value, 0.75);
  assert.deepEqual(
    sfxSource.connections[0].connections,
    [engine.masterGain],
    'hit sounds bypass the song gain and stay audible while muted',
  );
  engine.setSongMuted(false);
  assert.equal(engine.songGain.gain.value, 1);
  engine.setSongMuted(true);
  engine.clear();
  await engine.loadFile(file('next.ogg', 2), {
    time: 0,
    speed: 1,
    playing: false,
    onDecodeError() {},
  });
  assert.equal(engine.songGain.gain.value, 0, 'mute persists across clear and reload');
  assert.equal(engine.startAt(0, 1), true);
  assert.equal(engine.context.sources.at(-1).connections[0], engine.songGain);

  const tempoEngine = new AudioEngine(resources(), () => TempoFakeContext);
  await tempoEngine.loadFile(file('tempo.ogg', 2), {
    time: 0,
    speed: 1,
    playing: false,
    onDecodeError() {},
  });
  assert.equal(tempoEngine.setTempo(TempoMap.constant(0.75), true), true);
  assert.equal(tempoEngine.startAt(1, 1), true);
  let source = tempoEngine.context.sources.at(-1);
  assert.notEqual(source.buffer, tempoEngine.buffer, 'pitch preservation stretches the buffer');
  assert.equal(source.buffer.sampleRate, tempoEngine.buffer.sampleRate);
  assert.equal(source.playbackRate.value, 1);
  assert.ok(Math.abs(source.startCalls[0][1] - 1 / 0.75) < 1e-9);
  tempoEngine.context.currentTime = 10 + 4 / 3;
  assert.ok(Math.abs(tempoEngine.clockTime(0, 1) - 2) < 1e-9);
  assert.equal(tempoEngine.syncPlaybackRate(2, 1), true);
  assert.equal(source.playbackRate.value, 1);
  const cached = tempoEngine.stretchedBuffer;
  assert.equal(tempoEngine.setTempo(TempoMap.constant(0.75), true), false);
  assert.equal(tempoEngine.activeSongBuffer().buffer, cached);
  assert.equal(tempoEngine.setTempo(TempoMap.constant(1.25), true), true);
  assert.equal(tempoEngine.stretchedBuffer, null, 'key change invalidates the stretched cache');

  assert.equal(tempoEngine.setTempo(TempoMap.constant(1.5), false), true);
  tempoEngine.context.currentTime = 10;
  assert.equal(tempoEngine.startAt(1, 1), true);
  source = tempoEngine.context.sources.at(-1);
  assert.equal(source.buffer, tempoEngine.buffer, 'follow-rate keeps the original buffer');
  assert.equal(source.playbackRate.value, 1.5);
  assert.equal(source.startCalls[0][1], 1);
  tempoEngine.context.currentTime = 10 + 2 / 1.5;
  assert.ok(Math.abs(tempoEngine.clockTime(0, 1) - 3) < 1e-9);

  const ramp = TempoMap.linearRamp(1, 1.5, 1);
  tempoEngine.context.currentTime = 10;
  tempoEngine.setTempo(ramp, false);
  tempoEngine.startAt(0, 1);
  source = tempoEngine.context.sources.at(-1);
  assert.equal(source.playbackRate.value, 1);
  tempoEngine.syncPlaybackRate(0.5, 1);
  assert.ok(Math.abs(source.playbackRate.value - 1.25) < 1e-9);
  tempoEngine.syncPlaybackRate(1, 2);
  assert.ok(Math.abs(source.playbackRate.value - 3) < 1e-9);

  await tempoEngine.loadSfxSet('arcade', {
    just: 'just.ogg',
    great: 'great.ogg',
  });
  tempoEngine.setTempo(TempoMap.constant(1.5), false);
  tempoEngine.setSfxSchedule(Float64Array.from([1, 30, 0, 0, 1]), 'auto');
  tempoEngine.context.currentTime = 10;
  tempoEngine.pumpSfxSchedule(0.4, 1, true);
  const scheduled = tempoEngine.context.sources.at(-1);
  assert.ok(Math.abs(scheduled.startCalls[0][0] - (10 + 0.1 / 1.5)) < 1e-9);

  // Nightcore beat accompaniment schedules on the tempo-mapped timeline and routes through songGain.
  const ncBefore = tempoEngine.context.sources.length;
  tempoEngine.setNightcoreSchedule(Float64Array.from([2, 0.5, 0, 0.75, 1]));
  tempoEngine.resetNightcoreSchedule(0.4, true, 1);
  assert.equal(tempoEngine.context.sources.length, ncBefore + 2);
  const firstBeat = tempoEngine.context.sources[ncBefore];
  const secondBeat = tempoEngine.context.sources[ncBefore + 1];
  assert.equal(firstBeat.connections[0], tempoEngine.nightcoreGain);
  assert.equal(tempoEngine.nightcoreGain.connections[0], tempoEngine.songGain);
  assert.ok(Math.abs(firstBeat.startCalls[0][0] - (10 + 0.1 / 1.5)) < 1e-9);
  assert.ok(Math.abs(secondBeat.startCalls[0][0] - (10 + 0.35 / 1.5)) < 1e-9);
  tempoEngine.stopScheduledNightcore();
  assert.equal(firstBeat.stopCalls, 1);
  assert.equal(secondBeat.stopCalls, 1);
  tempoEngine.setNightcoreSchedule(null);

  const fallback = new AudioEngine(resources(), () => FakeContext);
  await fallback.loadFile(file('fallback.ogg', 2), {
    time: 0,
    speed: 1,
    playing: false,
    onDecodeError() {},
  });
  fallback.setTempo(TempoMap.constant(0.75), true);
  assert.equal(fallback.startAt(0, 1), true);
  const fallbackSource = fallback.context.sources.at(-1);
  assert.equal(fallbackSource.buffer, fallback.buffer);
  assert.ok(Math.abs(fallbackSource.playbackRate.value - 0.75) < 1e-12);
}
await playbackLifecycle();
await songAndStaleFileRequests();
await sfxLifecycle();
await batchSfx();
await scheduledSfx();
await ensureRunningChecks();
await resourceIdentityAndEvents();
await shortAndLongAudioEventSequences();
await muteAndTempo();
console.log('audio engine tests passed');
